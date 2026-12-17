//! One sandboxed renderer process; bounded, numbered frames preserve its VM.
mod deadline;
use crate::{
    engine::{self, Page},
    protocol::{self, Command, Envelope, RenderRequest, Reply},
    runtime,
};
use anyhow::{bail, Context, Result};
use std::{
    io::{self, BufReader, Read, Write},
    process::{Child, ChildStdin, Stdio},
    rc::Rc,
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
        self.send(payload)
    }
    pub fn render_reply(&mut self, request: &RenderRequest) -> Result<Reply> {
        self.send(Command::<&RenderRequest>::Render { request })
    }
    /// Have the worker compile its built-in libraries ahead of a render that uses `limits`.
    pub fn prepare(&mut self, limits: &crate::limits::Limits) -> Result<()> {
        self.send(Command::<Box<RenderRequest>, &str>::Prepare {
            limits: limits.clone(),
        })?;
        Ok(())
    }
    pub fn scan_stylesheet(&mut self, css: &str) -> Result<Vec<String>> {
        Ok(self
            .send(Command::<Box<RenderRequest>, &str>::ScanStylesheet { css })?
            .import_targets)
    }
    fn send<R: serde::Serialize + std::borrow::Borrow<RenderRequest>, S: serde::Serialize>(
        &mut self,
        payload: Command<R, S>,
    ) -> Result<Reply> {
        if let Command::Render { request } = &payload {
            request.borrow().validate_for_mode(self.mode)?;
        }
        let scanning = matches!(&payload, Command::ScanStylesheet { .. });
        let image_operation = matches!(&payload, Command::Image { .. });
        let script_http_allowed = matches!(
            &payload,
            Command::Tick { .. } | Command::CompleteScriptHttp { .. }
        );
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
            let reply = if self.mode == crate::limits::ResourceMode::Expanded {
                deadline::wait_for_reply(
                    &self.replies,
                    self.child.id(),
                    remaining,
                    self.timeout * 2,
                )??
            } else {
                self.replies
                    .recv_timeout(remaining)
                    .context("Renderer response deadline exceeded")??
            };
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
            if (!scanning && !reply.import_targets.is_empty())
                || reply.import_targets.len() > protocol::MAX_STYLE_IMPORTS
                || reply
                    .import_targets
                    .iter()
                    .any(|target| !protocol::valid_import_target(target))
                || (scanning
                    && (reply.page.is_some()
                        || reply.frame.is_some()
                        || reply.navigation.is_some()))
            {
                bail!("Invalid stylesheet discovery reply");
            }
            if !reply.commits.is_empty() {
                bail!("Renderer forged broker navigation commits");
            }
            if reply.script_http.len() > protocol::SCRIPT_HTTP_BATCH
                || (!script_http_allowed && !reply.script_http.is_empty())
                || reply.script_http.iter().any(|request| !request.id_valid())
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
    pub fn render(&mut self, request: &RenderRequest) -> Result<Page> {
        self.render_reply(request)?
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
    expanded: metis_engine::css_import::Sheets,
    request: RenderRequest,
    vm: Option<runtime::Session>,
    warnings: Vec<String>,
    started: Instant,
    // None uses the original request HTML directly.
    last_html: Option<Rc<Vec<u8>>>,
    parsed: Option<engine::ParsedDocument>,
    #[cfg(test)]
    parses: usize,
    keep_last_html: bool,
    last_warnings: Vec<String>,
    last_pending: bool,
    /// When the last page was produced and what it cost; a page that keeps
    /// changing is re-sent no more often than twice its own cost.
    last_page_end: Option<Instant>,
    last_page_cost: Duration,
    interaction: Option<Interaction>,
}
/// How long after a user action a script may still move the view to what it opened,
/// as long as browsers keep transient activation.
const ACTIVATION: Duration = Duration::from_secs(5);
struct Interaction {
    at: Instant,
    target: usize,
    focused: Option<usize>,
}
/// Whether anything in the markup could ever run script: a script or noscript element, an
/// inline event handler attribute or a `javascript:` address. Buttons and summaries count too: the page
/// lists them as actions only when the VM has numbered them. Deliberately generous; a false
/// positive only costs the VM start, a false negative would silence a page.
pub(crate) fn may_run_script(html: &str) -> bool {
    let bytes = html.as_bytes();
    let at = |index: usize, word: &[u8]| {
        bytes
            .get(index..index + word.len())
            .is_some_and(|part| part.eq_ignore_ascii_case(word))
    };
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'<' if at(index, b"<script")
                || at(index, b"<noscript")
                || at(index, b"<button")
                || at(index, b"<summary") =>
            {
                return true
            }
            b'j' | b'J' if at(index, b"javascript:") => return true,
            // ` onclick=`, `"onload =`, `/onerror=`: a name of at least two letters after `on`.
            b'o' | b'O'
                if at(index, b"on")
                    && index > 0
                    && matches!(
                        bytes[index - 1],
                        b' ' | b'\t' | b'\n' | b'\r' | b'"' | b'\'' | b'/'
                    )
                    && {
                        let rest = &bytes[index + 2..];
                        let letters = rest.iter().take_while(|b| b.is_ascii_alphabetic()).count();
                        letters >= 2
                            && rest[letters..]
                                .iter()
                                .find(|b| !b.is_ascii_whitespace())
                                .is_some_and(|b| *b == b'=')
                    } =>
            {
                return true
            }
            _ => {}
        }
    }
    false
}

impl Document {
    fn new(mut request: RenderRequest) -> Result<Self> {
        request.validate()?;
        // A page with nothing that can run script has no use for a JavaScript realm. The static
        // path starts about 70 ms and 10 MiB sooner and can retain its tree across resizes.
        if request.javascript && !may_run_script(&request.html) {
            request.javascript = false;
        }
        let expanded = metis_engine::css_import::prepare(&request);
        request.style_imports = Default::default();
        let mut warnings = Vec::new();
        let vm = if request.javascript {
            match runtime::Session::new_document_with_styles(
                request.html.as_bytes(),
                metis_engine::css_import::Sources {
                    raw: &request.resources,
                    expanded: &expanded,
                },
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
        if vm.is_none() {
            // A runtime prepared for this document is of no use to one that runs no script.
            runtime::discard_prepared();
        }
        Ok(Self {
            request,
            expanded,
            vm,
            warnings,
            started: Instant::now(),
            last_html: None,
            parsed: None,
            #[cfg(test)]
            parses: 0,
            keep_last_html: false,
            last_warnings: Vec::new(),
            last_pending: false,
            last_page_end: None,
            last_page_cost: Duration::ZERO,
            interaction: None,
        })
    }
    /// Never publish a partial snapshot. Drop the failed realm and keep only
    /// the last fully rendered input so that resizing still works.
    fn stop_script(&mut self) -> &'static str {
        self.vm = None;
        self.interaction = None;
        self.keep_last_html = self
            .last_html
            .as_ref()
            .is_some_and(|bytes| !bytes.is_empty());
        if self.keep_last_html {
            "last rendered page"
        } else {
            "original HTML"
        }
    }

    /// Run background script work and collect the requests it made. A realm that fails is
    /// dropped and the page stays readable.
    fn advance(
        &mut self,
        work: impl FnOnce(&mut runtime::Session) -> Result<()>,
    ) -> Vec<protocol::ScriptHttpRequest> {
        let Some(vm) = &mut self.vm else {
            return Vec::new();
        };
        match work(vm).and_then(|()| take_requests(vm).context("resource handoff")) {
            Ok(requests) => requests,
            Err(stage) => {
                let view = self.stop_script();
                self.warnings.push(format!(
                    "JavaScript background task failed or reached its limit; showing {view} ({stage})"
                ));
                Vec::new()
            }
        }
    }
    /// Opening a panel usually focuses its first field, at once or after loading code for it.
    /// The action itself focuses its own target, which the user is already looking at.
    fn follow_focus(&mut self, page: &mut Option<Page>) -> Result<()> {
        let (Some(page), Some(vm), Some(interaction)) = (page, &self.vm, &self.interaction) else {
            return Ok(());
        };
        if interaction.at.elapsed() > ACTIVATION {
            self.interaction = None;
            return Ok(());
        }
        let moved = vm
            .focused()?
            .filter(|&node| Some(node) != interaction.focused && node != interaction.target);
        page.focus = moved.and_then(|node| page.link_for_node(node));
        if page.focus.is_some() {
            self.interaction = None;
        }
        Ok(())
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
            vm.shared_snapshot()
        });
        let html = match snapshot {
            Some(Ok(html)) => Some(html),
            Some(Err(error)) => {
                let view = self.stop_script();
                // Display only the fixed stage label. The cause may contain page data.
                self.warnings.push(format!(
                    "JavaScript DOM exceeded limits; showing {view} ({error})"
                ));
                self.last_html.clone().filter(|_| self.keep_last_html)
            }
            None if self.keep_last_html => self.last_html.clone(),
            None => None,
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
        let unchanged = match (&html, &self.last_html) {
            (Some(new), Some(old)) => Rc::ptr_eq(new, old) || new == old,
            (None, None) => true,
            _ => false,
        };
        // Return a settled page even when unchanged so the client can stop
        // polling without running another snapshot of this realm.
        if only_if_changed
            && pending
            && unchanged
            && warnings == self.last_warnings
            && pending == self.last_pending
        {
            return Ok(None);
        }
        if !unchanged {
            let updated = match (&mut self.parsed, &self.last_html, &html) {
                (Some(tree), Some(old), Some(new)) => tree.update_snapshot(old, new),
                _ => false,
            };
            if !updated {
                self.parsed = None;
            }
        }
        let mut parsed = match self.parsed.take() {
            Some(parsed) => parsed,
            None => {
                #[cfg(test)]
                {
                    self.parses += 1;
                }
                let mode = self.request.limits.mode;
                match &html {
                    Some(snapshot) => engine::ParsedDocument::parse_snapshot(snapshot, mode)?,
                    None => engine::ParsedDocument::parse(self.request.html.as_bytes(), mode)?,
                }
            }
        };
        if self.vm.is_none() {
            parsed.detach_runtime();
        }
        let mut page = engine::render_parsed(
            &parsed,
            width,
            metis_engine::css_import::Sources {
                raw: &self.request.resources,
                expanded: &self.expanded,
            },
            &self.request.base_url,
            &self.request.csp,
        )?;
        let static_reflow = !self.request.javascript
            && self.request.limits.worker_memory_mb >= 192
            && self.last_page_end.is_some()
            && parsed.cacheable_for_static_reflow();
        self.parsed = (parsed.cacheable() || static_reflow).then_some(parsed);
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
/// Pages cheaper than this are always re-sent promptly.
const HEAVY_PAGE: Duration = Duration::from_millis(50);

pub fn run(memory_mb: usize, mode: crate::limits::ResourceMode) -> Result<()> {
    if !(64..=mode.worker_memory_ceiling()).contains(&memory_mb) {
        bail!("Invalid worker memory limit");
    }
    for (resource, limit) in [
        (libc::RLIMIT_AS, memory_mb as u64 * 1024 * 1024),
        (
            libc::RLIMIT_CPU,
            if mode == crate::limits::ResourceMode::Expanded {
                600
            } else {
                60
            },
        ),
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
        let mut import_targets = Vec::new();
        let mut script_http = Vec::new();
        let operation = operation_label(&envelope.payload);
        let result = (|| -> Result<(Option<Page>, bool)> {
            match envelope.payload {
                Command::Prepare { limits } => {
                    if document.is_some()
                        || limits.mode != mode
                        || limits.worker_memory_mb > memory_mb
                    {
                        bail!("Invalid renderer preparation request");
                    }
                    runtime::prepare(&limits)?;
                    Ok((None, false))
                }
                Command::ScanStylesheet { css } => {
                    if document.is_some()
                        || css.len() > crate::limits::Limits::for_mode(mode).resource_bytes
                    {
                        bail!("Invalid stylesheet discovery request");
                    }
                    import_targets = metis_engine::css_import::targets(&css);
                    Ok((None, false))
                }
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
                    document = Some(Document::new(*request)?);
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
                    // A realm dropped by an earlier failure has nothing to complete.
                    script_http = doc.advance(|vm| vm.complete_script_http(&result));
                    // A completed request rarely changes what is on screen; let
                    // the throttled path decide instead of laying out the whole
                    // document after every one of them.
                    let mut page = doc.page(width, true)?;
                    doc.follow_focus(&mut page)?;
                    if doc.vm.is_none() {
                        script_http.clear();
                    }
                    Ok((page, false))
                }
                Command::Tick { width } => {
                    let doc = document.as_mut().context("No active document")?;
                    let elapsed = doc.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                    script_http = doc.advance(|vm| vm.tick(elapsed));
                    let mut page = doc.page(width, true)?;
                    doc.follow_focus(&mut page)?;
                    // A snapshot failure can discard the realm during this
                    // tick. Do not send a request it can no longer consume.
                    if doc.vm.is_none() {
                        script_http.clear();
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
                        doc.interaction = Some(Interaction {
                            at: Instant::now(),
                            target,
                            focused: vm.focused()?,
                        });
                        vm.event(target, &kind, value.as_deref())?
                    } else {
                        false
                    };
                    let mut page = doc.page(width, false)?;
                    doc.follow_focus(&mut page)?;
                    Ok((page, prevented))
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
                import_targets,
                commits: Vec::new(),
                page,
                frame: output_frame,
                prevented,
                error: None,
            },
            Err(error) => Reply {
                id: envelope.id,
                navigation: None,
                script_http: Vec::new(),
                import_targets: Vec::new(),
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

fn take_requests(vm: &mut runtime::Session) -> Result<Vec<protocol::ScriptHttpRequest>> {
    let mut requests = Vec::new();
    while requests.len() < protocol::SCRIPT_HTTP_BATCH {
        let Some(request) = vm.take_script_http()? else {
            break;
        };
        requests.push(request);
    }
    Ok(requests)
}

fn operation_label(command: &Command) -> &'static str {
    match command {
        Command::Prepare { .. } => "preparation",
        Command::ScanStylesheet { .. } => "stylesheet discovery",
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
            style_imports: Default::default(),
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
            style_imports: Default::default(),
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
                style_imports: Default::default(),
                resources: Default::default(),base_url:"https://fixture.invalid/".into(),navigation_timing:None,csp:vec![],limits:Default::default(),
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
    fn reflow_document(html: &str, javascript: bool) -> Document {
        Document::new(RenderRequest {
            version: 1,
            html: html.into(),
            width: 60,
            javascript,
            style_imports: Default::default(),
            resources: Default::default(),
            base_url: "https://fixture.invalid/".into(),
            navigation_timing: None,
            csp: vec![],
            limits: Default::default(),
        })
        .unwrap()
    }

    #[test]
    fn markup_that_cannot_run_script_is_recognised_conservatively() {
        for quiet in [
            "<p>Turn on = off</p>",
            "<p>Python=3 and icon=2</p>",
            "<a href='/javascripture'>x</a><p class=on>y</p>",
            "<p data-on=1 title='on'>z</p>",
            "<p>ok <style>p{color:red}</style></p>",
            "",
        ] {
            assert!(!may_run_script(quiet), "{quiet}");
        }
        for scripted in [
            "<script>1</script>",
            "<SCRIPT src=a.js></SCRIPT>",
            "<svg><script>1</script></svg>",
            "<noscript>x</noscript>",
            "<form><BUTTON>Go</BUTTON></form>",
            "<details><SUMMARY>Read more</SUMMARY>Body</details>",
            "<body onload=init()>",
            "<a href='#' ONCLICK = 'go()'>x</a>",
            "<img src=x onerror\n=boom()>",
            "<div title=a/onmouseover=boom()>",
            "<a href='JavaScript:void(0)'>x</a>",
            "<a href=\"x\"onfocus=a()>x</a>",
        ] {
            assert!(may_run_script(scripted), "{scripted}");
        }
    }

    #[test]
    fn script_free_pages_skip_the_vm_and_render_like_the_static_path() {
        let html = "<h1>Title</h1><p>Plain <a href='/x'>link</a> text</p><ul><li>One</li><li>Two</li></ul><form action='/s'><input name=q><input type=submit value=Go></form>";
        let mut quiet = reflow_document(html, true);
        assert!(quiet.vm.is_none() && !quiet.request.javascript);
        let page = quiet.page(60, false).unwrap().unwrap();
        let mut off = reflow_document(html, false);
        let expected = off.page(60, false).unwrap().unwrap();
        assert_eq!(page.lines, expected.lines);
        assert_eq!(page.links.len(), 2, "the link and the form");
        assert!(page.warnings.is_empty() && !page.has_timers);
        // Resizing still works without a VM.
        let wide = quiet.page(100, true).unwrap().unwrap();
        assert!(wide.text().contains("Plain"));
        for scripted in [
            "<p>Hi</p><script>document.title='t'</script>",
            "<button onclick=\"document.title='t'\">Go</button>",
            "<p>Hi</p><noscript>Enable JavaScript</noscript>",
            "<form><button>Go</button></form>",
        ] {
            let document = reflow_document(scripted, true);
            assert!(
                document.vm.is_some() && document.request.javascript,
                "{scripted}"
            );
        }
    }

    #[test]
    fn failed_snapshot_keeps_only_the_last_complete_layout() {
        let mut document = reflow_document(
            r#"<main>Shell</main><script>
            const root=document.querySelector('main');
            root.innerHTML='<a href="/result">Loaded result</a>';
            setTimeout(()=>{
              root.textContent='Broken partial output';
              let node=root;
              for(let i=0;i<270;i++) node=node.appendChild(document.createElement('div'));
            },1);
        </script>"#,
            true,
        );
        let first = document.page(60, false).unwrap().unwrap();
        assert!(first.text().contains("Loaded result"));
        document.vm.as_mut().unwrap().tick(4).unwrap();
        let retained = document.page(60, true).unwrap().unwrap();
        assert!(document.vm.is_none() && !retained.has_timers);
        assert_eq!(retained.lines, first.lines);
        assert!(retained
            .warnings
            .iter()
            .any(|w| w.contains("showing last rendered page")));
        let resized = document.page(100, false).unwrap().unwrap();
        assert_eq!(resized.links[0].target, "/result");
        assert!(!resized.text().contains("Broken") && !resized.text().contains("Shell"));
        assert_eq!(document.parses, 1);
    }

    #[test]
    fn failed_first_snapshot_uses_original_html() {
        let mut document = reflow_document(
            r#"<main>Original</main><script>
            let node=document.querySelector('main');node.textContent='Incomplete';
            for(let i=0;i<270;i++)node=node.appendChild(document.createElement('div'));
        </script>"#,
            true,
        );
        let page = document.page(60, false).unwrap().unwrap();
        assert!(page.text().contains("Original") && !page.text().contains("Incomplete"));
        assert!(document.vm.is_none() && !page.has_timers);
        assert!(page
            .warnings
            .iter()
            .any(|w| w.contains("showing original HTML")));
    }

    #[test]
    fn summary_toggles_only_its_body_and_hides_fixed_actions_across_reflow() {
        let mut document = reflow_document(
            r#"<details><p>Before</p><summary>Languages</summary>
                <img src='/icon.png' alt='Icon'><a href='/one'>First</a>
                <details><summary>More</summary>Nested text</details>
                <summary>Extra</summary>
                <div style="position:fixed;right:0;bottom:0"><a href='/help'>Help</a></div>
                </details><p>Article</p>"#,
            true,
        );
        let first = document.page(60, false).unwrap().unwrap();
        let id = first.links[0].node_id.unwrap();
        let check_closed = |page: &engine::Page| {
            assert_eq!(page.links.len(), 1);
            assert!(page.links[0].click_only && page.text().contains("[1]+ Languages"));
            assert!(!page.text().contains("Before") && !page.text().contains("Extra"));
            assert!(page.images.is_empty() && page.dock.is_none());
        };
        check_closed(&first);
        assert!(!document
            .vm
            .as_mut()
            .unwrap()
            .event(id, "click", None)
            .unwrap());
        let open = document.page(60, true).unwrap().unwrap();
        assert!(open.text().contains("[1]- Languages") && open.text().contains("Before"));
        assert!(open.text().contains("Extra") && !open.text().contains("Nested text"));
        assert_eq!(open.images.len(), 1);
        assert!(open.dock.is_some());
        assert_eq!(open.links.len(), 4);
        assert_eq!(open.links[1].target, "/one");
        let nested = open.links[2].node_id.unwrap();
        document
            .vm
            .as_mut()
            .unwrap()
            .event(nested, "click", None)
            .unwrap();
        assert!(document
            .page(45, false)
            .unwrap()
            .unwrap()
            .text()
            .contains("Nested text"));
        document
            .vm
            .as_mut()
            .unwrap()
            .event(id, "click", None)
            .unwrap();
        check_closed(&document.page(45, true).unwrap().unwrap());
    }

    #[test]
    fn disclosure_content_remains_readable_without_a_live_action() {
        let html = "<details><summary data-metis-node-id='3'>More</summary>Answer</details><details>Unlabelled</details>";
        for javascript in [false, true] {
            let mut doc = reflow_document(html, javascript);
            let page = doc.page(60, false).unwrap().unwrap();
            assert!(page.text().contains("Unlabelled"));
            let readable = if javascript {
                assert!(!page.text().contains("Answer"));
                doc.stop_script();
                doc.page(50, false).unwrap().unwrap()
            } else {
                page
            };
            assert!(readable.text().contains("Answer") && readable.links.is_empty());
        }
    }

    #[test]
    fn click_reuses_simple_text_then_reparses_a_new_link() {
        let mut document = reflow_document(
            r#"<button>Change</button><p>Original</p><script>
              const label=document.querySelector('p');
              let count=0;
              document.querySelector('button').onclick=()=>{
                if (++count===1) label.textContent='Updated';
                else label.innerHTML='<a href="/next">Next</a>';
              };
            </script>"#,
            true,
        );
        let first = document.page(60, false).unwrap().unwrap();
        let target = first.links[0].node_id.unwrap();
        for (expected, parses) in [("Updated", 1), ("Next", 2)] {
            document
                .vm
                .as_mut()
                .unwrap()
                .event(target, "click", None)
                .unwrap();
            let page = document.page(60, true).unwrap().unwrap();
            assert!(page.text().contains(expected));
            assert_eq!(document.parses, parses);
            assert_eq!(page.links.len(), parses);
            if parses == 2 {
                assert_eq!(page.links[1].target, "/next");
                assert_ne!(page.links[1].node_id, Some(target));
            }
        }
    }

    #[test]
    fn reflow_reuses_the_parse_but_rechecks_media_and_dom_changes() {
        let mut document = reflow_document(
            r#"<style>@media (max-width:640px){.wide{display:none}}</style>
                <a class=wide href="/a">Wide</a><p id="msg">Original</p>
                <script>setTimeout(()=>document.getElementById('msg').textContent='Changed',1)</script>"#,
            true,
        );
        let first = document.page(60, false).unwrap().unwrap();
        assert!(first.links.is_empty());
        let bytes = document.last_html.clone().unwrap();
        let wide = document.page(100, false).unwrap().unwrap();
        assert_eq!(wide.links.len(), 1);
        assert!(wide.text().contains("Original"));
        assert!(Rc::ptr_eq(&bytes, document.last_html.as_ref().unwrap()));
        assert_eq!(document.parses, 1);

        document.vm.as_mut().unwrap().tick(5).unwrap();
        let changed = document.page(100, true).unwrap().unwrap();
        assert!(changed.text().contains("Changed"));
        assert_eq!(document.parses, 1);
        document.advance(|_| anyhow::bail!("test failure"));
        let retained = document.page(60, false).unwrap().unwrap();
        assert!(retained.links.is_empty());
        assert!(retained.text().contains("Changed"));
        assert_eq!(document.parses, 1);
    }

    #[test]
    fn static_reflow_only_retains_bounded_larger_trees_after_a_second_layout() {
        for (html, parses) in [
            ("<p>Stable</p>".to_owned(), 1),
            (format!("<p>Stable</p><!--{}-->", "x".repeat(512 * 1024)), 2),
            (format!("<p>Stable</p>{}", "<!---->".repeat(6000)), 2),
            (
                format!("<p>Stable</p><!--{}-->", "x".repeat(1536 * 1024)),
                3,
            ),
            (format!("<p>Stable</p>{}", "<!---->".repeat(32_000)), 3),
        ] {
            let mut document = reflow_document(&html, false);
            for width in [60, 100, 70] {
                assert!(document
                    .page(width, false)
                    .unwrap()
                    .unwrap()
                    .text()
                    .contains("Stable"));
            }
            assert_eq!(document.parses, parses);
            assert!(document.last_html.is_none());
        }
    }

    #[test]
    fn larger_tree_reuse_preserves_responsive_layout_and_respects_worker_memory() {
        let html = format!(
            "<style>@media (max-width:640px){{a{{display:none}}}}</style><a href='/a'>Action</a>{}",
            "<!---->".repeat(6000)
        );
        for (budget, parses) in [(192, 2), (128, 3)] {
            let mut doc = reflow_document(&html, false);
            doc.request.limits.worker_memory_mb = budget;
            for (width, links) in [(60, 0), (100, 1), (64, 0)] {
                let page = doc.page(width, false).unwrap().unwrap();
                assert_eq!(page.links.len(), links);
                assert_eq!(page.text().contains("Action"), links == 1);
            }
            assert_eq!(doc.parses, parses);
        }
    }

    #[test]
    fn heavy_changing_pages_are_throttled_but_light_ones_are_not() {
        let request = RenderRequest {
            version: 1,
            html: "<p id=a>one</p><script>setInterval(()=>{document.getElementById('a').textContent=String(Math.random())},1);</script>".into(),
            width: 80,
            javascript: true,
            style_imports: Default::default(),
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
