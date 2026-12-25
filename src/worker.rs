//! One sandboxed renderer process; bounded, numbered frames preserve its VM.
mod deadline;
#[cfg(test)]
mod tests;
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
    crashed: bool,
    mode: crate::limits::ResourceMode,
}

const STREAM_CLOSED: &str = "Renderer closed IPC stream";

/// What ended the renderer, in words the reader can act on. The sandbox launcher reports a
/// signal that ended the renderer inside it as 128 plus the signal number.
fn crash_cause(status: std::process::ExitStatus) -> String {
    use std::os::unix::process::ExitStatusExt;
    let signal = status
        .signal()
        .or_else(|| status.code().and_then(|code| code.checked_sub(128)))
        .filter(|signal| *signal > 0);
    let cause = match signal {
        Some(libc::SIGABRT) | Some(libc::SIGSEGV) | Some(libc::SIGBUS) => {
            "it ran out of memory or stack".to_owned()
        }
        Some(libc::SIGKILL) | Some(libc::SIGXCPU) => {
            "it used up its CPU time or the system stopped it".to_owned()
        }
        Some(libc::SIGSYS) => "the sandbox blocked a system call".to_owned(),
        Some(signal) => format!("signal {signal}"),
        None => format!("exit code {}", status.code().unwrap_or(-1)),
    };
    format!("The page renderer stopped: {cause}. Press r to reload, or E for Expanded mode")
}

impl Worker {
    pub fn spawn(limits: &crate::limits::Limits) -> Result<Self> {
        limits.validate()?;
        let mut child = crate::security::sandbox()?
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
                    .and_then(|frame| frame.context(STREAM_CLOSED))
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
            crashed: false,
            mode: limits.mode,
        })
    }
    pub fn healthy(&self) -> bool {
        self.healthy
    }
    pub fn request(&mut self, payload: Command) -> Result<Reply> {
        self.send(payload)
    }
    pub fn discover(&mut self, request: &RenderRequest) -> Result<Page> {
        self.send(Command::<&RenderRequest>::Discover { request })?
            .page
            .context("Missing discovery page")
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
        if let Command::Render { request } | Command::Discover { request } = &payload {
            request.borrow().validate_for_mode(self.mode)?;
        }
        let scanning = matches!(&payload, Command::ScanStylesheet { .. });
        let image_operation = matches!(&payload, Command::Image { .. });
        let script_http_allowed = matches!(
            &payload,
            Command::Tick { .. } | Command::CompleteScriptHttp { .. } | Command::Sockets { .. }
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
            if reply.sockets.len() > protocol::SOCKET_ACTIONS
                || (!script_http_allowed && !reply.sockets.is_empty())
            {
                bail!("Unexpected WebSocket actions");
            }
            for action in &reply.sockets {
                action.validate()?;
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
            let ended = self.ended_by_itself();
            let _ = self.child.kill();
            let _ = self.child.wait();
            // Only a lost stream is a crash; a refused reply already says why.
            if let Some(status) = ended {
                if result
                    .as_ref()
                    .is_err_and(|error| format!("{error:#}").contains(STREAM_CLOSED))
                {
                    self.crashed = true;
                    return result.context(crash_cause(status));
                }
            }
        }
        result
    }
    /// The exit status of a renderer that stopped without being told to.
    fn ended_by_itself(&mut self) -> Option<std::process::ExitStatus> {
        // The pipe closes a moment before the process can be reaped.
        for _ in 0..50 {
            match self.child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                Err(_) => break,
            }
        }
        None
    }
    /// True once the renderer process has died on its own.
    pub fn crashed(&self) -> bool {
        self.crashed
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
    /// Console output of a realm that has since been dropped.
    console: Vec<String>,
    last_console: usize,
    /// How long the page's scripts took to start.
    script_time: Duration,
    started: Instant,
    paused_at: Option<Instant>,
    // None uses the original request HTML directly.
    last_html: Option<Rc<Vec<u8>>>,
    parsed: Option<engine::ParsedDocument>,
    #[cfg(test)]
    parses: usize,
    keep_last_html: bool,
    script_failed: bool,
    last_warnings: Vec<String>,
    last_pending: bool,
    /// The page was at rest, and this turn is only about where the reader is.
    only_moved: bool,
    /// When the last page was produced and what it cost; a page that keeps
    /// changing is re-sent no more often than twice its own cost.
    last_page_end: Option<Instant>,
    last_page_cost: Duration,
    interaction: Option<Interaction>,
    /// Sizes of the pictures that arrived so far; `None` when none are shown.
    pictures: Option<Rc<engine::Pictures>>,
    /// How long the page may still run turns back to back; see `BRISK`.
    brisk: Duration,
    /// Where the reader is, as last told to the page.
    row: usize,
    /// Pictures on the page just laid out whose file is here, for the scripts waiting for them.
    arrived: Vec<(usize, u32, u32)>,
}
/// How long after a user action a script may still move the view to what it opened,
/// as long as browsers keep transient activation.
const ACTIVATION: Duration = Duration::from_secs(5);
/// A tick runs the page's due work for this long, so that an application starts in seconds. A
/// page that never comes to rest would use half a processor that way, so each has only so much
/// of it: some to start with, and some more after every user action.
const TURNS: Duration = Duration::from_millis(50);
const BRISK: Duration = Duration::from_secs(15);
const BRISK_AGAIN: Duration = Duration::from_secs(5);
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
        let pictures = request.pictures.then(Rc::default);
        // A page with nothing that can run script has no use for a JavaScript realm. The static
        // path starts about 70 ms and 10 MiB sooner and can retain its tree across resizes.
        if request.javascript && !may_run_script(&request.html) {
            request.javascript = false;
        }
        let expanded = metis_engine::css_import::prepare(&request);
        request.style_imports = Default::default();
        let mut warnings = Vec::new();
        let script_start = Instant::now();
        let vm = if request.javascript {
            match runtime::Session::new_document_with_sources(
                request.html.as_bytes(),
                runtime::DocumentSources {
                    scripts: &request.script_sources,
                    styles: metis_engine::css_import::Sources {
                        raw: &request.resources,
                        expanded: &expanded,
                    },
                    storage: &request.storage,
                },
                &request.base_url,
                &request.csp,
                &request.limits,
                metis_engine::Viewport::new(request.width, request.rows),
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
        let script_time = script_start.elapsed();
        Ok(Self {
            request,
            expanded,
            vm,
            warnings,
            console: Vec::new(),
            last_console: 0,
            script_time,
            started: Instant::now(),
            paused_at: None,
            last_html: None,
            parsed: None,
            #[cfg(test)]
            parses: 0,
            keep_last_html: false,
            script_failed: false,
            last_warnings: Vec::new(),
            last_pending: false,
            only_moved: false,
            last_page_end: None,
            last_page_cost: Duration::ZERO,
            interaction: None,
            brisk: BRISK,
            pictures,
            row: 0,
            arrived: Vec::new(),
        })
    }
    fn set_suspended(&mut self, suspended: bool, now: Instant) {
        if suspended {
            self.paused_at.get_or_insert(now);
            self.interaction = None;
        } else if let Some(paused) = self.paused_at.take() {
            self.started += now.duration_since(paused);
        }
    }
    /// Never publish a partial snapshot. Drop the failed realm and keep only
    /// the last fully rendered input so that resizing still works.
    fn stop_script(&mut self) -> &'static str {
        // Whatever stopped it (heap or deadline), a view it was still building never comes.
        if let Some(vm) = self.vm.take() {
            self.script_failed = true;
            self.console = vm.console;
        }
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
        let done = work(vm).and_then(|()| take_requests(vm).context("resource handoff"));
        let styles = std::mem::take(&mut vm.loaded_styles);
        if !styles.is_empty() {
            self.request.resources.extend(styles);
            // The markup may be unchanged: draw it again all the same.
            self.parsed = None;
            self.last_html = None;
        }
        match done {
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
    fn add_pictures(&mut self, sizes: Vec<(String, u32, u32)>) -> Result<()> {
        const MOST: usize = 512;
        let known = self.pictures.as_mut().context("Pictures are off")?;
        if sizes.len() > 128
            || known.len() + sizes.len() > MOST
            || sizes
                .iter()
                .any(|(source, w, h)| source.len() > 131_072 || *w > 16_384 || *h > 16_384)
        {
            bail!("Invalid picture sizes");
        }
        Rc::make_mut(known).extend(sizes.into_iter().map(|(source, w, h)| (source, (w, h))));
        Ok(())
    }
    /// An explicit toggle. A request this page cannot satisfy is dropped, so the
    /// view does not switch on by itself later. Reflows keep an accepted choice
    /// even while the landmark is temporarily gone.
    fn set_reader(&mut self, width: usize, enabled: bool) -> Result<Option<Page>> {
        let previous = self.request.reader;
        self.request.reader = enabled;
        match self.page(width, false) {
            Ok(page) => {
                self.request.reader = enabled && page.as_ref().is_some_and(|page| page.reader);
                Ok(page)
            }
            Err(error) => {
                self.request.reader = previous;
                Err(error)
            }
        }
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
            vm.resize(width, Some(self.request.rows))
                .context("Viewport update failed")?;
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
            self.script_failed |= vm.take_heap_exhaustion();
            warnings.extend(vm.warnings.clone());
        }
        let console = self.vm.as_ref().map_or(&self.console, |vm| &vm.console);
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
        // polling without running another snapshot of this realm. A settled page that was
        // only told where the reader is has nothing new to send either.
        if only_if_changed
            && (pending || self.only_moved)
            && !self.script_failed
            && unchanged
            && warnings == self.last_warnings
            && console.len() == self.last_console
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
        parsed.pictures.clone_from(&self.pictures);
        parsed.row = self.row;
        parsed.new_layout = self.request.new_layout;
        let mut page = engine::render_parsed_view(
            &parsed,
            metis_engine::Viewport::new(width, self.request.rows),
            metis_engine::css_import::Sources {
                raw: &self.request.resources,
                expanded: &self.expanded,
            },
            &self.request.base_url,
            &self.request.csp,
            self.request.reader,
        )?;
        let static_reflow = !self.request.javascript
            && self.request.limits.worker_memory_mb >= 192
            && self.last_page_end.is_some()
            && parsed.cacheable_for_static_reflow();
        self.parsed = (parsed.cacheable() || static_reflow).then_some(parsed);
        self.last_html = html;
        let console = self.vm.as_ref().map_or(&self.console, |vm| &vm.console);
        page.console.clone_from(console);
        self.last_console = console.len();
        let millis = |time: Duration| time.as_millis().min(u128::from(u32::MAX)) as u32;
        page.timing = Some((millis(self.script_time), millis(page_started.elapsed())));
        self.last_warnings = warnings.clone();
        self.last_pending = pending;
        self.last_page_cost = page_started.elapsed();
        self.last_page_end = Some(Instant::now());
        page.warnings.extend(warnings);
        page.script_failed = std::mem::take(&mut self.script_failed);
        self.arrived.clear();
        if let (Some(_), Some(known)) = (&self.vm, &self.pictures) {
            let here = page.awaited.iter().filter_map(|(node, source)| {
                let (width, height) = known.get(source)?;
                Some((*node, *width, *height))
            });
            self.arrived.extend(here);
        }
        // Scripts learn where the elements are now; what they do about it is the next turn's.
        let mut pending = pending;
        let places = std::mem::take(&mut page.places);
        if let Some(vm) = self.vm.as_mut().filter(|_| !places.is_empty()) {
            vm.placed(&places)?;
            page.follows_scroll = vm.follows_scroll()?;
            pending = vm.has_timers()?;
        }
        // They are told on the next turn, so there has to be one.
        self.last_pending = pending || !self.arrived.is_empty();
        page.has_timers = self.last_pending;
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
/// Keep the sandbox's existing lifetime CPU and address-space limits. Large sites,
/// opaque origins and reduced worker budgets always get a fresh process.
pub(crate) const PAUSED_LIMIT: usize = 2;

fn can_park(request: &RenderRequest) -> bool {
    request.limits.mode == crate::limits::ResourceMode::Standard
        && request.limits.worker_memory_mb >= crate::limits::Limits::default().worker_memory_mb
        && request.html.len()
            + request
                .resources
                .values()
                .chain(request.script_sources.values())
                .chain(request.style_imports.bodies.values())
                .map(String::len)
                .sum::<usize>()
            <= 256 * 1024
        && crate::csp::Policy::new(&request.base_url, &request.csp).keeps_origin()
}

pub(crate) fn can_pair(first: &RenderRequest, second: &RenderRequest) -> bool {
    if !can_park(first) || !can_park(second) {
        return false;
    }
    let origin = |url: &str| {
        url::Url::parse(url)
            .ok()
            .filter(|u| matches!(u.scheme(), "https" | "http"))
            .map(|u| u.origin())
    };
    origin(&first.base_url).is_some_and(|first| Some(first) == origin(&second.base_url))
}

/// Pages cheaper than this are always re-sent promptly.
const HEAVY_PAGE: Duration = Duration::from_millis(50);

pub fn run(memory_mb: usize, mode: crate::limits::ResourceMode) -> Result<()> {
    crate::security::enter(memory_mb, mode)?;
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = io::stdout().lock();
    let mut document: Option<Document> = None;
    let mut parked: Vec<Document> = Vec::new();
    while let Some(frame) = protocol::frame(&mut input, protocol::request_limit(mode))? {
        let envelope: Envelope = serde_json::from_slice(&frame)?;
        // The envelope owns its decoded strings. Release the potentially
        // large escaped frame before allocating a document or running code.
        drop(frame);
        let mut output_frame = None;
        let mut import_targets = Vec::new();
        let mut script_http = Vec::new();
        let operation = operation_label(&envelope.payload);
        let background = matches!(
            envelope.payload,
            Command::Tick { .. } | Command::CompleteScriptHttp { .. } | Command::Sockets { .. }
        );
        let clock_update = matches!(
            envelope.payload,
            Command::SetSuspended { .. }
                | Command::SetCookies { .. }
                | Command::Park
                | Command::RestoreParked { .. }
                | Command::ForgetParked { .. }
        );
        let result = (|| -> Result<(Option<Page>, bool)> {
            if !clock_update && document.as_ref().is_some_and(|doc| doc.paused_at.is_some()) {
                bail!("Document is suspended");
            }
            match envelope.payload {
                Command::SetSuspended { suspended } => {
                    document
                        .as_mut()
                        .context("No active document")?
                        .set_suspended(suspended, Instant::now());
                    Ok((None, false))
                }
                Command::SetCookies { cookies } => {
                    if cookies.len() > crate::protocol::STORAGE_BYTES {
                        bail!("Invalid cookie text");
                    }
                    let doc = document.as_ref().context("No active document")?;
                    if let Some(vm) = &doc.vm {
                        vm.set_cookies(&cookies)?;
                    }
                    Ok((None, false))
                }
                Command::Park => {
                    let doc = document.as_ref().context("No active document")?;
                    if doc.paused_at.is_none() || !can_park(&doc.request) {
                        bail!("Document cannot be parked");
                    }
                    if parked.len() == PAUSED_LIMIT {
                        parked.remove(0);
                    }
                    parked.push(document.take().context("No document")?);
                    Ok((None, false))
                }
                Command::RestoreParked {
                    slot,
                    keep_current,
                    databases,
                    source,
                    cleared,
                    local,
                } => {
                    if databases.len() > crate::protocol::STORAGE_BYTES
                        || !crate::protocol::storable(&local)
                    {
                        bail!("Invalid local storage snapshot");
                    }
                    if slot >= parked.len() || (keep_current && document.is_none()) {
                        bail!("Invalid document slot");
                    }
                    let mut restored = parked.remove(slot);
                    let now = Instant::now();
                    if keep_current {
                        let mut doc = document.take().context("No document")?;
                        doc.set_suspended(true, now);
                        parked.push(doc);
                    }
                    if let Some(vm) = &restored.vm {
                        vm.refresh_local(&local, source.as_deref(), cleared, &databases)?;
                    }
                    restored.set_suspended(false, now);
                    document = Some(restored);
                    Ok((None, false))
                }
                Command::ForgetParked { slot } => {
                    if slot >= parked.len() {
                        bail!("Invalid document slot");
                    }
                    parked.remove(slot);
                    Ok((None, false))
                }
                Command::Discover { request } => {
                    validate_worker_request(&request, mode, memory_mb)?;
                    if document.is_some()
                        || request.javascript
                        || !request.storage.is_empty()
                        || parked
                            .iter()
                            .any(|other| !can_pair(&other.request, &request))
                    {
                        bail!("Invalid document discovery");
                    }
                    // Only what the head asks for is needed: nothing is laid out here.
                    let page = engine::discover(
                        request.html.as_bytes(),
                        metis_engine::Viewport::new(request.width, request.rows),
                        &request.base_url,
                        &request.csp,
                        request.limits.mode,
                    )?;
                    Ok((Some(page), false))
                }
                Command::Prepare { limits } => {
                    if document.is_some()
                        || !parked.is_empty()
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
                Command::CommitLocation { kind, parts, width } => {
                    let doc = document.as_mut().context("No active document")?;
                    parts.validate()?;
                    let mut old = url::Url::parse(&doc.request.base_url)?;
                    let mut next = url::Url::parse(&parts.href)?;
                    old.set_fragment(None);
                    next.set_fragment(None);
                    if old.origin() != next.origin()
                        || kind == crate::protocol::NavigationKind::Reload
                        || (!kind.history() && old != next)
                    {
                        bail!("Location commit changes the document");
                    }
                    if let Some(vm) = &mut doc.vm {
                        vm.commit_navigation(&parts, kind)?;
                    } else if kind.history() {
                        bail!("History needs a live document");
                    }
                    doc.request.base_url = parts.href;
                    Ok((doc.page(width, false)?, false))
                }
                Command::Image { request } => {
                    output_frame = Some(metis_engine::media::decode(request)?);
                    Ok((None, false))
                }
                Command::Pictures { sizes, width } => {
                    let doc = document.as_mut().context("No active document")?;
                    doc.add_pictures(sizes)?;
                    Ok((doc.page(width, false)?, false))
                }
                Command::Render { request } => {
                    validate_worker_request(&request, mode, memory_mb)?;
                    let width = request.width;
                    if parked
                        .iter()
                        .any(|other| !can_pair(&other.request, &request))
                    {
                        bail!("Incompatible parked document");
                    }
                    // Only the explicitly paused slot may survive a navigation.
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
                Command::Reader { width, enabled } => {
                    let doc = document.as_mut().context("No active document")?;
                    Ok((doc.set_reader(width, enabled)?, false))
                }
                Command::Resize { width, rows } => {
                    let doc = document.as_mut().context("No active document")?;
                    if let Some(rows) = rows {
                        doc.request.rows = rows.clamp(1, 240);
                    }
                    Ok((doc.page(width, false)?, false))
                }
                Command::Edit {
                    target,
                    kind,
                    value,
                    width,
                } => {
                    if target == 0
                        || target > engine::MAX_NODES
                        || kind.len() > 16
                        || value.len() > 8192
                    {
                        bail!("Invalid control edit");
                    }
                    let doc = document.as_mut().context("No active document")?;
                    let vm = doc.vm.as_mut().context("No interactive document")?;
                    doc.brisk = doc.brisk.max(BRISK_AGAIN);
                    doc.interaction = Some(Interaction {
                        at: Instant::now(),
                        target,
                        focused: vm.focused()?,
                    });
                    let prevented = vm.edit_control(target, &kind, &value)?;
                    let mut page = doc.page(width, false)?;
                    doc.follow_focus(&mut page)?;
                    Ok((page, prevented))
                }
                Command::Fields {
                    fields,
                    submit,
                    submitter,
                    width,
                } => {
                    if fields.len() > 256
                        || fields
                            .iter()
                            .any(|f| f.target > engine::MAX_NODES || f.value.len() > 65_536)
                        || fields.iter().map(|f| f.value.len()).sum::<usize>() > 65_536
                        || [submit, submitter]
                            .iter()
                            .flatten()
                            .any(|id| *id > engine::MAX_NODES)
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
                            prevented = vm.event(
                                target,
                                "submit",
                                submitter.map(|id| id.to_string()).as_deref(),
                            )?;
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
                Command::Sockets { events, width } => {
                    let doc = document.as_mut().context("No active document")?;
                    script_http = doc.advance(|vm| vm.complete_sockets(&events));
                    let mut page = doc.page(width, true)?;
                    doc.follow_focus(&mut page)?;
                    if doc.vm.is_none() {
                        script_http.clear();
                    }
                    Ok((page, false))
                }
                Command::Tick { width, row } => {
                    let doc = document.as_mut().context("No active document")?;
                    doc.only_moved = row.is_some() && !doc.last_pending;
                    let elapsed = doc.started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                    let arrived = std::mem::take(&mut doc.arrived);
                    doc.row = row.map_or(doc.row, |row| row.min(engine::MAX_LINES));
                    let mut brisk = doc.brisk;
                    let slice = TURNS.min(brisk);
                    script_http = doc.advance(|vm| {
                        if !arrived.is_empty() {
                            vm.pictures_arrived(&arrived)?;
                        }
                        if let Some(row) = row {
                            vm.scrolled(row)?;
                        }
                        let began = Instant::now();
                        let clock = || elapsed.saturating_add(began.elapsed().as_millis() as u32);
                        let done = vm.tick_for(clock, slice);
                        brisk = brisk.saturating_sub(began.elapsed().min(TURNS));
                        done
                    });
                    doc.brisk = brisk;
                    let mut page = doc.page(width, true)?;
                    doc.only_moved = false;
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
                        || !matches!(
                            kind.as_str(),
                            "click" | "input" | "change" | "submit" | "escape"
                        )
                        || value.as_ref().is_some_and(|v| v.len() > 65_536)
                    {
                        bail!("Invalid DOM event");
                    }
                    let doc = document.as_mut().context("No active document")?;
                    let prevented = if let Some(vm) = &mut doc.vm {
                        doc.brisk = doc.brisk.max(BRISK_AGAIN);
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
        let navigation = if result.is_ok() && !clock_update {
            document
                .as_ref()
                .and_then(|doc| doc.vm.as_ref())
                .map(|vm| vm.take_navigation())
                .transpose()?
                .flatten()
        } else {
            None
        };
        // An error reply carries nothing, so changes made before it wait for the next one.
        let storage = document
            .as_ref()
            .filter(|_| result.is_ok() && !clock_update)
            .and_then(|doc| doc.vm.as_ref())
            .and_then(|vm| vm.take_storage().ok())
            .unwrap_or_default();
        let sockets = document
            .as_ref()
            .filter(|_| result.is_ok() && background)
            .and_then(|doc| doc.vm.as_ref())
            .and_then(|vm| vm.take_sockets().ok())
            .unwrap_or_default();
        let reply = match result {
            Ok((page, prevented)) => Reply {
                id: envelope.id,
                navigation,
                script_http,
                sockets,
                import_targets,
                commits: Vec::new(),
                storage,
                page,
                frame: output_frame,
                prevented,
                error: None,
            },
            Err(error) => Reply {
                id: envelope.id,
                navigation: None,
                script_http: Vec::new(),
                sockets: Vec::new(),
                import_targets: Vec::new(),
                commits: Vec::new(),
                storage: Default::default(),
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
        Command::SetCookies { .. } => "cookie refresh",
        Command::Sockets { .. } => "WebSocket",
        Command::SetSuspended { .. }
        | Command::Park
        | Command::RestoreParked { .. }
        | Command::ForgetParked { .. } => "document clock",
        Command::Discover { .. } => "document discovery",
        Command::CommitLocation { .. } => "location commit",
        Command::Image { .. } => "image",
        Command::Pictures { .. } => "picture sizes",
        Command::Render { .. } => "render",
        Command::Event { .. } => "event",
        Command::Edit { .. } => "control edit",
        Command::Fields { .. } => "form fields",
        Command::Resize { .. } => "resize",
        Command::Reader { .. } => "reader view",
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
mod crash_tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn a_dead_renderer_says_what_ended_it() {
        let status = |raw| crash_cause(std::process::ExitStatus::from_raw(raw));
        // A direct signal and the launcher's 128 + signal exit code read the same.
        for raw in [libc::SIGABRT, (128 + libc::SIGABRT) << 8] {
            assert!(status(raw).contains("out of memory"), "{}", status(raw));
        }
        assert!(status(libc::SIGKILL).contains("CPU time"));
        assert!(status(libc::SIGSYS).contains("sandbox blocked"));
        assert!(status(3 << 8).contains("exit code 3"));
    }
}
