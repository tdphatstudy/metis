//! One sandboxed renderer process; bounded, numbered frames preserve its VM.
use crate::{
    engine::{self, Page},
    protocol::{self, Command, Envelope, RenderRequest, Reply},
    runtime,
};
use anyhow::{bail, Context, Result};
use std::{
    io::{self, BufReader, Read, Write},
    process::{Child, ChildStdin, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

pub struct Worker {
    child: Child,
    input: Option<ChildStdin>,
    replies: mpsc::Receiver<Result<Reply>>,
    sequence: u64,
    timeout: Duration,
    healthy: bool,
    mode: crate::limits::ResourceMode,
}
impl Worker {
    pub fn spawn(limits: &crate::limits::Limits) -> Result<Self> {
        limits.validate()?;
        let mut child = crate::sandbox()?
            .arg("--worker-resource-mode")
            .arg(limits.mode.as_str())
            .arg("--worker-memory-mb")
            .arg(limits.worker_memory_mb.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Cannot start sandboxed renderer; check metis doctor")?;
        let input = child.stdin.take();
        let stdout = child.stdout.take().context("worker stdout")?;
        let stderr = child.stderr.take().context("worker stderr")?;
        let (send, replies) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let result = protocol::frame(&mut reader, engine::MAX_OUTPUT)
                    .and_then(|frame| frame.context("Renderer closed IPC stream"))
                    .and_then(|data| {
                        serde_json::from_slice::<Reply>(&data).context("Invalid renderer reply")
                    });
                let failed = result.is_err();
                if send.send(result).is_err() || failed {
                    break;
                }
            }
        });
        // Drain bounded chunks without retaining diagnostics containing page data.
        std::thread::spawn(move || {
            let mut reader = stderr;
            let mut buffer = [0u8; 1024];
            while matches!(reader.read(&mut buffer),Ok(n) if n>0) {}
        });
        Ok(Self {
            child,
            input,
            replies,
            sequence: 0,
            timeout: Duration::from_millis(limits.worker_timeout_ms),
            healthy: true,
            mode: limits.mode,
        })
    }
    pub fn healthy(&self) -> bool {
        self.healthy
    }
    pub fn request(&mut self, payload: Command) -> Result<Reply> {
        if let Command::Render { request } = &payload {
            request.validate_for_mode(self.mode)?;
        }
        let image_operation = matches!(&payload, Command::Image { .. });
        let script_http_allowed = matches!(&payload, Command::Tick { .. });
        let mut recoverable = false;
        self.sequence += 1;
        let encoded = protocol::encode_request(
            &Envelope {
                id: self.sequence,
                payload,
            },
            self.mode,
        )?;
        let mut input = self.input.take().context("Renderer input unavailable")?;
        let (sent, written) = mpsc::sync_channel(1);
        // A compromised renderer cannot stall the broker by refusing stdin.
        std::thread::spawn(move || {
            let result = input.write_all(&encoded).and_then(|()| input.flush());
            let _ = sent.send((input, result));
        });
        let start = Instant::now();
        let result = (|| -> Result<Reply> {
            let (input, result) = written
                .recv_timeout(self.timeout)
                .context("Renderer input deadline exceeded")?;
            self.input = Some(input);
            result?;
            let remaining = self.timeout.saturating_sub(start.elapsed());
            // Expanded profiles let one request spend up to twice the deadline in CPU, because an
            // application-sized script legitimately needs more than the wall deadline of CPU on a
            // loaded host; the wall deadline and its three-times ceiling are unchanged.
            let cpu_budget = if self.mode == crate::limits::ResourceMode::Expanded {
                self.timeout * 2
            } else {
                self.timeout
            };
            let reply = wait_for_reply(&self.replies, self.child.id(), remaining, cpu_budget)??;
            if reply.id != self.sequence {
                bail!("Renderer reply sequence mismatch");
            }
            if let Some(error) = &reply.error {
                // A bounded codec rejection leaves the document VM intact. Transport,
                // framing and validation failures still terminate the worker.
                recoverable = image_operation
                    && reply.page.is_none()
                    && reply.frame.is_none()
                    && reply.prevented;
                bail!("Renderer: {}", crate::clean(error));
            }
            if !reply.commits.is_empty() {
                bail!("Renderer forged broker navigation commits");
            }
            if reply
                .script_http
                .as_ref()
                .is_some_and(|request| !script_http_allowed || !request.id_valid())
            {
                bail!("Invalid script HTTP request ID");
            }
            if let Some(navigation) = &reply.navigation {
                navigation.validate()?;
            }
            if let Some(page) = &reply.page {
                page.validate()?;
            }
            if let Some(frame) = &reply.frame {
                frame.validate()?;
            }
            Ok(reply)
        })();
        if result.is_err() && !recoverable {
            self.healthy = false;
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        result
    }
    pub fn render(&mut self, request: RenderRequest) -> Result<Page> {
        request.validate_for_mode(self.mode)?;
        self.request(Command::Render { request })?
            .page
            .context("Missing initial page")
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Document {
    request: RenderRequest,
    vm: Option<runtime::Session>,
    warnings: Vec<String>,
    started: Instant,
    last_html: Vec<u8>,
    keep_last_html: bool,
    last_warnings: Vec<String>,
    last_pending: bool,
    /// When the last page was produced and what it cost; a page that keeps
    /// changing is re-sent no more often than twice its own cost.
    last_page_end: Option<Instant>,
    last_page_cost: Duration,
}
impl Document {
    fn new(request: RenderRequest) -> Result<Self> {
        request.validate()?;
        let mut warnings = Vec::new();
        let vm = if request.javascript {
            match runtime::Session::new_document(
                request.html.as_bytes(),
                &request.resources,
                &request.base_url,
                &request.csp,
                &request.limits,
                request.width,
                request.navigation_timing,
            ) {
                Ok(vm) => Some(vm),
                Err(error) => {
                    let detail: String = engine::safe_text(&format!("{error:#}"))
                        .replace(['\n', '\t'], " ")
                        .chars()
                        .take(180)
                        .collect();
                    warnings.push(format!("JavaScript failed or reached resource limit; showing original HTML ({detail})"));
                    None
                }
            }
        } else {
            None
        };
        Ok(Self {
            request,
            vm,
            warnings,
            started: Instant::now(),
            last_html: Vec::new(),
            keep_last_html: false,
            last_warnings: Vec::new(),
            last_pending: false,
            last_page_end: None,
            last_page_cost: Duration::ZERO,
        })
    }
    fn page(&mut self, width: usize, only_if_changed: bool) -> Result<Option<Page>> {
        // Background churn (an application still mounting) would otherwise spend
        // a third or more of every tick re-serializing and re-laying out a DOM
        // nobody can read yet. Wait until the work is a small share of the time.
        if only_if_changed
            && self.vm.is_some()
            && self.last_pending
            && self.last_page_cost >= HEAVY_PAGE
        {
            if let Some(end) = self.last_page_end {
                if end.elapsed() < self.last_page_cost * 2 {
                    return Ok(None);
                }
            }
        }
        let page_started = Instant::now();
        let snapshot = self.vm.as_mut().map(|vm| {
            vm.set_viewport(width).context("Viewport update failed")?;
            vm.snapshot()
        });
        let html = match snapshot {
            Some(Ok(html)) => html,
            Some(Err(error)) => {
                self.vm = None;
                // Display only the fixed stage label. The cause may contain page data.
                self.warnings.push(format!(
                    "JavaScript DOM exceeded limits; showing original HTML ({error})"
                ));
                self.request.html.as_bytes().to_vec()
            }
            None if self.keep_last_html => self.last_html.clone(),
            None => self.request.html.as_bytes().to_vec(),
        };
        let mut warnings = self.warnings.clone();
        if let Some(vm) = &self.vm {
            warnings.extend(vm.warnings.clone());
        }
        let pending = self
            .vm
            .as_ref()
            .map(|vm| vm.has_timers())
            .transpose()?
            .unwrap_or(false);
        // Return a settled page even when unchanged so the client can stop
        // polling without running another snapshot of this realm.
        if only_if_changed
            && pending
            && html == self.last_html
            && warnings == self.last_warnings
            && pending == self.last_pending
        {
            return Ok(None);
        }
        let mut page = engine::render_with_policy_in_mode(
            &html,
            width,
            &self.request.resources,
            &self.request.base_url,
            &self.request.csp,
            self.request.limits.mode,
        )?;
        self.last_html = html;
        self.last_warnings = warnings.clone();
        self.last_pending = pending;
        self.last_page_cost = page_started.elapsed();
        self.last_page_end = Some(Instant::now());
        page.warnings.extend(warnings);
        page.has_timers = pending;
        Ok(Some(page))
    }
}
fn validate_worker_request(
    request: &RenderRequest,
    mode: crate::limits::ResourceMode,
    memory_mb: usize,
) -> Result<()> {
    request.validate_for_mode(mode)?;
    if request.limits.worker_memory_mb > memory_mb {
        bail!("Renderer memory budget exceeds trusted worker allocation");
    }
    Ok(())
}
/// Lifetime CPU ceiling of one renderer process. Per-request deadlines are the
/// runaway guard; this only stops a page that keeps timers or animations alive
/// for a very long time, which used to kill an idle YouTube tab after ~3 minutes.
const LIFETIME_CPU_SECONDS: u64 = 600;
/// CPU time a process has consumed, read by the broker from procfs. `None`
/// when unreadable, in which case callers must keep the wall-clock deadline.
fn process_cpu(pid: u32) -> Option<Duration> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Fields after the parenthesised command name; utime and stime are 14 and 15.
    let rest = stat.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace();
    let utime: u64 = fields.nth(11)?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    // SAFETY: sysconf has no preconditions.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if ticks <= 0 {
        return None;
    }
    Some(Duration::from_secs_f64(
        (utime + stime) as f64 / ticks as f64,
    ))
}
/// Waits for a reply. Past the wall deadline, a worker that is still burning
/// CPU it has not used up (a loaded host slows wall time, not work) gets
/// 100 ms extensions, never beyond three times the deadline; a worker that
/// uses no CPU, or whose CPU cannot be read, fails at the wall deadline.
/// Pages cheaper than this are always re-sent promptly.
const HEAVY_PAGE: Duration = Duration::from_millis(50);

fn wait_for_reply(
    replies: &mpsc::Receiver<Result<Reply>>,
    pid: u32,
    wall: Duration,
    cpu_budget: Duration,
) -> Result<Result<Reply>> {
    let start = Instant::now();
    let cpu_start = process_cpu(pid);
    let mut last = cpu_start;
    let mut deadline = start + wall;
    loop {
        match replies.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(reply) => return Ok(reply),
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("Renderer closed IPC stream"),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // Extend only while the worker keeps making CPU progress (at
                // least one clock tick since the last check) and has not used
                // up its budget. A starved but working process still counts;
                // an idle or stuck one does not.
                let now = process_cpu(pid);
                let progressed = match (now, last) {
                    (Some(now), Some(last)) => {
                        now.saturating_sub(last) >= Duration::from_millis(10)
                    }
                    _ => false,
                };
                let used = now
                    .zip(cpu_start)
                    .map(|(now, before)| now.saturating_sub(before));
                last = now.or(last);
                let busy = progressed && used.is_some_and(|used| used < cpu_budget);
                if start.elapsed() >= wall * 3 || !busy {
                    bail!("Renderer response deadline exceeded");
                }
                deadline = Instant::now() + Duration::from_millis(100);
            }
        }
    }
}
pub fn run(memory_mb: usize, mode: crate::limits::ResourceMode) -> Result<()> {
    if !(64..=mode.worker_memory_ceiling()).contains(&memory_mb) {
        bail!("Invalid worker memory limit");
    }
    for (resource, limit) in [
        (libc::RLIMIT_AS, memory_mb as u64 * 1024 * 1024),
        (libc::RLIMIT_CPU, LIFETIME_CPU_SECONDS),
    ] {
        let bound = libc::rlimit {
            rlim_cur: limit,
            rlim_max: limit,
        };
        // SAFETY: resource constants and pointer to initialized rlimit are valid.
        if unsafe { libc::setrlimit(resource, &bound) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    crate::security::restrict_worker()?;
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = io::stdout().lock();
    let mut document: Option<Document> = None;
    while let Some(frame) = protocol::frame(&mut input, protocol::request_limit(mode))? {
        let envelope: Envelope = serde_json::from_slice(&frame)?;
        // The envelope owns its decoded strings. Release the potentially
        // large escaped frame before allocating a document or running code.
        drop(frame);
        let mut output_frame = None;
        let mut script_http = None;
        let operation = operation_label(&envelope.payload);
        let result = (|| -> Result<(Option<Page>, bool)> {
            match envelope.payload {
                Command::CommitLocation { parts, width } => {
                    let doc = document.as_mut().context("No active document")?;
                    parts.validate()?;
                    let mut old = url::Url::parse(&doc.request.base_url)?;
                    let mut next = url::Url::parse(&parts.href)?;
                    old.set_fragment(None);
                    next.set_fragment(None);
                    if old != next {
                        bail!("Location commit changes the document");
                    }
                    if let Some(vm) = &mut doc.vm {
                        vm.commit_location(&parts)?;
                    }
                    doc.request.base_url = parts.href;
                    Ok((doc.page(width, false)?, false))
                }
                Command::Image { request } => {
                    output_frame = Some(metis_engine::media::decode(request)?);
                    Ok((None, false))
                }
                Command::Render { request } => {
                    validate_worker_request(&request, mode, memory_mb)?;
                    let width = request.width;
                    // A validated navigation replaces the old document. Do
                    // not retain two script heaps during the bootstrap.
                    drop(document.take());
                    document = Some(Document::new(request)?);
                    Ok((
                        document
                            .as_mut()
                            .context("Missing document")?
                            .page(width, false)?,
                        false,
                    ))
                }
                Command::Resize { width } => Ok((
                    document
                        .as_mut()
                        .context("No active document")?
                        .page(width, false)?,
                    false,
                )),
                Command::Fields {
                    fields,
                    submit,
                    width,
                } => {
                    if fields.len() > 256
                        || fields
                            .iter()
                            .any(|f| f.target > engine::MAX_NODES || f.value.len() > 65_536)
                        || fields.iter().map(|f| f.value.len()).sum::<usize>() > 65_536
                        || submit.is_some_and(|id| id > engine::MAX_NODES)
                    {
                        bail!("Invalid form event batch");
                    }
                    let doc = document.as_mut().context("No active document")?;
                    let mut prevented = false;
                    if let Some(vm) = &mut doc.vm {
                        for field in fields {
                            if vm.set_field(&field)? {
                                vm.event(field.target, "input", None)?;
                                vm.event(field.target, "change", None)?;
                            }
                        }
                        if let Some(target) = submit {
                            prevented = vm.event(target, "submit", None)?;
                        }
                    }
                    Ok((doc.page(width, false)?, prevented))
                }
                Command::CompleteScriptHttp { result, width } => {
                    let doc = document.as_mut().context("No active document")?;
                    doc.vm
                        .as_mut()
                        .context("No active script realm")?
                        .complete_script_http(&result)?;
                    // A completed request rarely changes what is on screen; let
                    // the throttled path decide instead of laying out the whole
                    // document after every one of them.
                    Ok((doc.page(width, false)?, false))
                }
                Command::Tick { width } => {
                    let doc = document.as_mut().context("No active document")?;
                    if let Some(vm) = &mut doc.vm {
                        let elapsed =
                            doc.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                        match vm
                            .tick(elapsed)
                            .and_then(|()| vm.take_script_http().context("resource handoff"))
                        {
                            Ok(request) => script_http = request,
                            Err(stage) => {
                                doc.vm = None;
                                doc.keep_last_html = !doc.last_html.is_empty();
                                let view = if doc.keep_last_html {
                                    "last rendered page"
                                } else {
                                    "original HTML"
                                };
                                doc.warnings.push(format!(
                                    "JavaScript background task failed or reached its limit; showing {view} ({stage})"
                                ));
                            }
                        }
                    }
                    let page = doc.page(width, true)?;
                    // A snapshot failure can discard the realm during this
                    // tick. Do not send a request it can no longer consume.
                    if doc.vm.is_none() {
                        script_http = None;
                    }
                    Ok((page, false))
                }
                Command::Event {
                    target,
                    kind,
                    value,
                    width,
                } => {
                    if target > engine::MAX_NODES
                        || !matches!(kind.as_str(), "click" | "input" | "change" | "submit")
                        || value.as_ref().is_some_and(|v| v.len() > 65_536)
                    {
                        bail!("Invalid DOM event");
                    }
                    let doc = document.as_mut().context("No active document")?;
                    let prevented = if let Some(vm) = &mut doc.vm {
                        vm.event(target, &kind, value.as_deref())?
                    } else {
                        false
                    };
                    Ok((doc.page(width, false)?, prevented))
                }
            }
        })();
        let navigation = if result.is_ok() {
            document
                .as_ref()
                .and_then(|doc| doc.vm.as_ref())
                .map(|vm| vm.take_navigation())
                .transpose()?
                .flatten()
        } else {
            None
        };
        let reply = match result {
            Ok((page, prevented)) => Reply {
                id: envelope.id,
                navigation,
                script_http,
                commits: Vec::new(),
                page,
                frame: output_frame,
                prevented,
                error: None,
            },
            Err(error) => Reply {
                id: envelope.id,
                navigation: None,
                script_http: None,
                commits: Vec::new(),
                page: None,
                frame: None,
                prevented: true,
                error: Some(failure_message(operation, &error)),
            },
        };
        let mut encoded = serde_json::to_vec(&reply)?;
        encoded.push(b'\n');
        if encoded.len() > engine::MAX_OUTPUT {
            bail!("Renderer output limit exceeded");
        }
        output.write_all(&encoded)?;
        output.flush()?;
    }
    Ok(())
}

fn operation_label(command: &Command) -> &'static str {
    match command {
        Command::CompleteScriptHttp { .. } => "script resource",
        Command::CommitLocation { .. } => "location commit",
        Command::Image { .. } => "image",
        Command::Render { .. } => "render",
        Command::Event { .. } => "event",
        Command::Fields { .. } => "form fields",
        Command::Resize { .. } => "resize",
        Command::Tick { .. } => "background tick",
    }
}

/// Context messages that the worker itself authored. Page-controlled exception
/// text never matches, so diagnostics cannot echo untrusted content.
const SAFE_FAILURE_PREFIXES: &[&str] = &[
    "JavaScript execution deadline exceeded",
    "JavaScript runtime allocation failed",
    "JavaScript context allocation failed",
    "JavaScript DOM result too large",
    "DOM ",
    "Mutated ",
    "HTML exceeds",
    "HTML fragment parser bootstrap failed",
    "URL parser bootstrap failed",
    "Selector bootstrap failed",
    "CSP lockdown failed",
    "Initial ",
    "Background heap recovery deadline",
    "Promise rejection",
    "diagnostic collection",
    "resource handoff",
    "runtime bridge",
    "Invalid ",
    "Extra snapshot nodes",
    "Missing snapshot node",
    "Location commit changes the document",
    "No active ",
];

fn failure_message(operation: &str, error: &anyhow::Error) -> String {
    let causes: Vec<String> = error
        .chain()
        .map(|cause| cause.to_string())
        .filter(|text| {
            text.len() <= 160 && SAFE_FAILURE_PREFIXES.iter().any(|p| text.starts_with(p))
        })
        .collect();
    let detail = if causes.is_empty() {
        "unclassified failure".to_string()
    } else {
        causes.join(" <- ")
    };
    format!("Document operation failed or exceeded its limits ({operation}: {detail})")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reply() -> Reply {
        serde_json::from_str(r#"{"id":1,"prevented":false}"#).expect("minimal reply")
    }
    /// Kills the child even when an assertion panics, so a failing test cannot
    /// leave a spinning process holding the harness' pipes open.
    struct Reaped(std::process::Child);
    impl Reaped {
        fn id(&self) -> u32 {
            self.0.id()
        }
    }
    impl Drop for Reaped {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    fn spinner() -> Reaped {
        Reaped(
            std::process::Command::new("sh")
                .args(["-c", "while :; do :; done"])
                .spawn()
                .expect("spawn busy child"),
        )
    }
    fn sleeper() -> Reaped {
        Reaped(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .expect("spawn idle child"),
        )
    }
    #[test]
    fn an_idle_worker_fails_at_the_wall_deadline() {
        let child = sleeper();
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        let error = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(5),
        )
        .err()
        .expect("deadline");
        assert!(error.to_string().contains("deadline exceeded"));
        assert!(start.elapsed() < Duration::from_millis(900));
    }
    #[test]
    fn a_busy_worker_gets_extensions_but_never_beyond_three_times_the_deadline() {
        let child = spinner();
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        let error = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(60),
        )
        .err()
        .expect("ceiling");
        assert!(error.to_string().contains("deadline exceeded"));
        let took = start.elapsed();
        assert!(
            took >= Duration::from_millis(850) && took < Duration::from_millis(2500),
            "{took:?}"
        );
    }
    #[test]
    fn a_busy_worker_replying_after_the_wall_deadline_still_succeeds() {
        let child = spinner();
        let (send, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            let _ = send.send(Ok(reply()));
        });
        let got = wait_for_reply(
            &replies,
            child.id(),
            Duration::from_millis(300),
            Duration::from_secs(60),
        )
        .expect("extended");
        assert_eq!(got.expect("reply").id, 1);
    }
    #[test]
    fn an_unreadable_cpu_clock_fails_closed_at_the_wall_deadline() {
        let (_keep, replies) = mpsc::sync_channel::<Result<Reply>>(1);
        let start = Instant::now();
        // PID 0 has no /proc entry, so no extension may be granted.
        assert!(wait_for_reply(
            &replies,
            0,
            Duration::from_millis(300),
            Duration::from_secs(5)
        )
        .is_err());
        assert!(start.elapsed() < Duration::from_millis(900));
    }
    #[test]
    fn failure_diagnostics_name_the_operation_and_hide_page_text() {
        use anyhow::Context;
        let error = Err::<(), _>(anyhow::anyhow!("secret page text <script>"))
            .context("JavaScript execution deadline exceeded (script 37 evaluation)")
            .context("DOM bootstrap failed")
            .unwrap_err();
        let message = failure_message("render", &error);
        assert_eq!(
            message,
            "Document operation failed or exceeded its limits (render: DOM bootstrap failed <- JavaScript execution deadline exceeded (script 37 evaluation))"
        );
        let opaque = anyhow::anyhow!("page-controlled\u{1b}[31m text");
        let message = failure_message("event", &opaque);
        assert!(message.contains("event: unclassified failure"));
        assert!(!message.contains("page-controlled"));
    }
    #[test]
    fn failure_diagnostics_bound_context_length() {
        let long = format!("DOM {}", "x".repeat(400));
        let message = failure_message("tick", &anyhow::anyhow!(long));
        assert!(message.contains("tick: unclassified failure"));
    }
    #[test]
    fn serialized_document_cannot_raise_trusted_worker_capacity() {
        use crate::limits::{Limits, ResourceMode};
        let request = RenderRequest {
            version: 1,
            html: "<p>page</p>".into(),
            width: 80,
            javascript: false,
            resources: Default::default(),
            base_url: "https://fixture.invalid/".into(),
            csp: vec![],
            navigation_timing: None,
            limits: Limits::expanded(),
        };
        let serialized = serde_json::to_vec(&request).unwrap();
        let request: RenderRequest = serde_json::from_slice(&serialized).unwrap();
        assert!(validate_worker_request(&request, ResourceMode::Standard, 192).is_err());
        assert!(validate_worker_request(&request, ResourceMode::Expanded, 192).is_err());
        validate_worker_request(&request, ResourceMode::Expanded, 384).unwrap();
    }
    #[test]
    fn failed_script_initialization_reports_bounded_cause_and_keeps_original_html() {
        let request = RenderRequest {
            version: 1,
            html: "<p>Original readable page</p><script>while(true){}</script>".into(),
            width: 80,
            javascript: true,
            resources: Default::default(),
            base_url: "https://fixture.invalid/".into(),
            csp: vec![],
            navigation_timing: None,
            limits: crate::limits::Limits {
                javascript_timeout_ms: 10,
                ..Default::default()
            },
        };
        let mut document = Document::new(request).unwrap();
        assert!(document.vm.is_none());
        let page = document.page(80, false).unwrap().unwrap();
        assert!(page.text().contains("Original readable page"));
        let warning = page
            .warnings
            .iter()
            .find(|warning| {
                warning.starts_with(
                    "JavaScript failed or reached resource limit; showing original HTML",
                )
            })
            .unwrap();
        assert!(
            warning.contains("JavaScript execution deadline exceeded"),
            "{warning}"
        );
        assert!(warning.len() < 300 && !warning.contains(['\n', '\t', '\x1b']));
    }

    #[test]
    fn idle_timer_and_message_queues_publish_their_final_pending_state_without_dom_changes() {
        for script in [
            "setTimeout(()=>{},1);",
            "const channel=new MessageChannel();channel.port1.onmessage=()=>{};channel.port2.postMessage(null);",
        ] {
            let request=RenderRequest {
                version:1,html:format!("<p>Stable content</p><script>{script}</script>"),width:80,javascript:true,
                resources:Default::default(),base_url:"https://fixture.invalid/".into(),navigation_timing:None,csp:vec![],limits:Default::default(),
            };
            let mut document=Document::new(request).unwrap();
            let first=document.page(80,false).unwrap().unwrap();
            assert!(first.has_timers,"{script}: {:?}",first.warnings);
            document.vm.as_mut().unwrap().tick(1).unwrap();
            let last=document.page(80,true).unwrap().expect("pending state change must reach broker");
            assert_eq!(first.lines,last.lines);assert!(!last.has_timers);
            let settled = document.page(80, true).unwrap().expect("settled page stops polling");
            assert!(!settled.has_timers);
        }
    }
    #[test]
    fn heavy_changing_pages_are_throttled_but_light_ones_are_not() {
        let request = RenderRequest {
            version: 1,
            html: "<p id=a>one</p><script>setInterval(()=>{document.getElementById('a').textContent=String(Math.random())},1);</script>".into(),
            width: 80,
            javascript: true,
            resources: Default::default(),
            base_url: "https://fixture.invalid/".into(),
            navigation_timing: None,
            csp: vec![],
            limits: Default::default(),
        };
        let mut document = Document::new(request).unwrap();
        assert!(document.page(80, false).unwrap().unwrap().has_timers);
        // A page that cost a lot to produce is not re-sent until twice that
        // time has passed...
        document.last_page_cost = Duration::from_millis(400);
        document.last_page_end = Some(Instant::now());
        document.vm.as_mut().unwrap().tick(5).unwrap();
        assert!(document.page(80, true).unwrap().is_none());
        // ...and once it has, the changed page goes out.
        document.last_page_end = Some(Instant::now() - Duration::from_millis(900));
        assert!(document.page(80, true).unwrap().is_some());
        // Cheap pages are never held back.
        document.last_page_cost = Duration::from_millis(5);
        document.last_page_end = Some(Instant::now());
        document.vm.as_mut().unwrap().tick(10).unwrap();
        assert!(document.page(80, true).unwrap().is_some());
    }
}
