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
            let reply = self
                .replies
                .recv_timeout(remaining)
                .context("Renderer response deadline exceeded")??;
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
    last_warnings: Vec<String>,
    last_pending: bool,
}
impl Document {
    fn new(request: RenderRequest) -> Result<Self> {
        request.validate()?;
        let mut warnings = Vec::new();
        let vm = if request.javascript {
            match runtime::Session::new_policy_with_width(
                request.html.as_bytes(),
                &request.resources,
                &request.base_url,
                &request.csp,
                &request.limits,
                request.width,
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
            last_warnings: Vec::new(),
            last_pending: false,
        })
    }
    fn page(&mut self, width: usize, only_if_changed: bool) -> Result<Option<Page>> {
        let snapshot = self.vm.as_mut().map(|vm| {
            vm.set_viewport(width)?;
            vm.snapshot()
        });
        let html = match snapshot {
            Some(Ok(html)) => html,
            Some(Err(_)) => {
                self.vm = None;
                self.warnings
                    .push("JavaScript DOM exceeded limits; showing original HTML".into());
                self.request.html.as_bytes().to_vec()
            }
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
        if only_if_changed
            && html == self.last_html
            && warnings == self.last_warnings
            && pending == self.last_pending
        {
            return Ok(None);
        }
        self.last_html = html.clone();
        self.last_warnings = warnings.clone();
        self.last_pending = pending;
        let mut page = engine::render_with_policy(
            &html,
            width,
            &self.request.resources,
            &self.request.base_url,
            &self.request.csp,
        )?;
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
pub fn run(memory_mb: usize, mode: crate::limits::ResourceMode) -> Result<()> {
    if !(64..=mode.worker_memory_ceiling()).contains(&memory_mb) {
        bail!("Invalid worker memory limit");
    }
    for (resource, limit) in [
        (libc::RLIMIT_AS, memory_mb as u64 * 1024 * 1024),
        (libc::RLIMIT_CPU, 60),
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
        let mut output_frame = None;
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
                Command::Tick { width } => {
                    let doc = document.as_mut().context("No active document")?;
                    if let Some(vm) = &mut doc.vm {
                        vm.tick(doc.started.elapsed().as_millis().min(u32::MAX as u128) as u32)?;
                    }
                    let mut page = doc.page(width, true)?;
                    // A final unchanged timer tick must still tell the UI to stop polling.
                    if page.is_none()
                        && doc
                            .vm
                            .as_ref()
                            .is_some_and(|vm| !vm.has_timers().unwrap_or(false))
                    {
                        page = doc.page(width, false)?;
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
                commits: Vec::new(),
                page,
                frame: output_frame,
                prevented,
                error: None,
            },
            Err(_) => Reply {
                id: envelope.id,
                navigation: None,
                commits: Vec::new(),
                page: None,
                frame: None,
                prevented: true,
                error: Some("Document operation failed or exceeded its limits".into()),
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

#[cfg(test)]
mod tests {
    use super::*;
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
                resources:Default::default(),base_url:"https://fixture.invalid/".into(),csp:vec![],limits:Default::default(),
            };
            let mut document=Document::new(request).unwrap();
            let first=document.page(80,false).unwrap().unwrap();
            assert!(first.has_timers,"{script}: {:?}",first.warnings);
            document.vm.as_mut().unwrap().tick(1).unwrap();
            let last=document.page(80,true).unwrap().expect("pending state change must reach broker");
            assert_eq!(first.lines,last.lines);assert!(!last.has_timers);
            assert!(document.page(80,true).unwrap().is_none());
        }
    }
}
