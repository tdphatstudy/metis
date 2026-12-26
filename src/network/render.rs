use super::*;

impl Broker {
    /// Only reuse an idle, suspended tab's process within the same origin. Carry the
    /// identity with the worker until render succeeds, so an error drops both.
    fn park_for(&mut self, request: &RenderRequest) -> Option<((u64, u64), crate::worker::Worker)> {
        let (key, _) = self.active.as_ref()?;
        let previous = self.cache.get(key)?;
        if key.0 == self.key.0
            || !self.transfers.idle()
            || !previous.request.javascript
            || !crate::worker::may_run_script(&previous.request.html)
            || !crate::worker::can_pair(&previous.request, request)
        {
            return None;
        }
        let (key, mut worker) = self.active.take()?;
        worker.request(crate::protocol::Command::Park).ok()?;
        Some((key, worker))
    }

    pub(super) fn render_document(
        &mut self,
        document: Document,
        width: usize,
        height: usize,
        javascript: bool,
        mut early: Option<Early<'_>>,
    ) -> Result<Outcome> {
        let reader = std::mem::take(&mut self.reader_next);
        let text = match document {
            Document::Download(response) => return Ok(Outcome::Download(response)),
            Document::Image(bytes, final_url) => {
                self.suspend();
                let frame = self.remember_image(bytes, final_url.to_string(), width, height)?;
                self.cache.retain(|(id, _), _| *id != self.key.0);
                return Ok(Outcome::Image {
                    frame,
                    url: final_url.to_string(),
                });
            }
            Document::Video(bytes, final_url) => {
                self.suspend();
                let clip = crate::video::decode(&bytes, width, height)?;
                self.cache.retain(|(id, _), _| *id != self.key.0);
                self.images.retain(|(id, _), _| *id != self.key.0);
                return Ok(Outcome::Video {
                    clip,
                    url: final_url.to_string(),
                });
            }
            Document::Text(text) => text,
        };
        // Kept only while the page may turn out too large for the Standard budget.
        let mut again = (text.method == reqwest::Method::GET
            && text.is_html
            && crate::admin::limits_for(&text.final_url, &self.limits).mode
                == crate::limits::ResourceMode::Standard)
            .then(|| text.clone());
        let document::Text {
            html,
            cut,
            is_html,
            headers,
            final_url,
            status,
            mitigated,
            challenge,
            method,
            redirected,
            navigation_start,
            time_origin_ms,
            response_start_ms,
            response_end_ms,
        } = *text;
        let wall =
            super::diagnose::challenged(status.as_u16(), mitigated, final_url.as_str(), &html);
        let elapsed_ms = || navigation_start.elapsed().as_millis().min(120_000) as u32;
        crate::trace::line(|| {
            format!(
                "document {} {} bytes after {} ms {final_url}",
                status.as_u16(),
                html.len(),
                elapsed_ms()
            )
        });
        let html = if is_html {
            html
        } else {
            format!(
                "<pre>{}</pre>",
                html.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            )
        };
        // Scripts of half a page would look for the other half, and may clear what is there.
        let javascript = javascript && !cut && !crate::admin::policy().no_javascript;
        let limits = crate::admin::limits_for(&final_url, &self.limits);
        let mut request = RenderRequest {
            version: 1,
            html,
            width,
            // Media previews reserve one extra line for their controls.
            rows: height.saturating_add(1).clamp(1, 240),
            javascript: false,
            reader: false,
            pictures: self.show_pictures,
            script_sources: Default::default(),
            style_imports: Default::default(),
            resources: Default::default(),
            limits: limits.clone(),
            base_url: final_url.to_string(),
            csp: headers.clone(),
            navigation_timing: None,
            storage: Default::default(),
            new_layout: new_layout(),
        };
        // Only a successful navigation may replace a live document. Discovery
        // stays in the same sandbox when it holds a compatible paused tab.
        let mut paired = self.park_for(&request);
        let mut retained = if let Some((key, _)) = &paired {
            let mut tabs = std::mem::take(&mut self.parked);
            if tabs.len() == crate::worker::PAUSED_LIMIT {
                tabs.remove(0);
            }
            tabs.push(PausedTab::new(*key));
            tabs
        } else {
            Vec::new()
        };
        self.suspend();
        // With no tab to pair, the renderer that reads the head goes on to render the page.
        let mut spare = None;
        let mut page = match &mut paired {
            Some((_, worker)) => worker.discover(&request)?,
            None => {
                let mut worker = crate::worker::Worker::spawn(&limits)?;
                let page = worker.discover(&request)?;
                spare = Some(worker);
                page
            }
        };
        crate::trace::line(|| format!("discovered {} resources", page.resources.len()));
        // A page whose scripts will run can be read before they have. That render uses a
        // renderer of its own, which must be gone before the script worker starts.
        let preview = early.is_some()
            // The reader view is built by the finished load; a full page first would jump.
            && !reader
            && paired.is_none()
            && javascript
            && is_html
            && challenge.is_none()
            && crate::worker::may_run_script(&request.html);
        // Standard mode only: start the script worker now and let it compile its libraries
        // while the subresources download. That is the discovery worker where there is one, so
        // at most one renderer is alive. Expanded mode keeps its memory peak as it was. Any
        // failure here only means the worker is started later, as before. The process is
        // started on this thread: the sandbox ends it when the thread that started it exits,
        // so only the compiling, which waits for the worker, runs on another thread.
        let may_prewarm = paired.is_none()
            && javascript
            && is_html
            && limits.mode == crate::limits::ResourceMode::Standard
            && crate::worker::may_run_script(&request.html);
        // The preview needs a renderer of its own, and only one may be alive.
        if preview {
            spare = None;
        }
        let mut prewarm = (may_prewarm && !preview)
            .then(|| start_prewarm(&limits, spare.take()))
            .flatten();
        append_document_policies(&mut request.csp, &page.policies)?;
        let policy = crate::csp::Policy::new(final_url.as_str(), &request.csp);
        let resource_base = url::Url::parse(&page.base_url)?;
        let resource_base = if policy.base(&resource_base) {
            resource_base
        } else {
            final_url.clone()
        };
        let page_cookies = Arc::new(self.cookies.fork(Some(final_url.as_str()), false));
        let allowed_origin = final_url.origin();
        let start = std::time::Instant::now();
        let mut total = 0;
        let mut warnings: Vec<String> = wall.into_iter().collect();
        if cut {
            warnings.push(format!(
                "Only the start of this page is shown, without its scripts: Document exceeds byte limit ({} bytes; mode: {})",
                limits.page_bytes, limits.mode
            ));
        }
        if status.is_client_error() || status.is_server_error() {
            warnings.push(format!("HTTP {}", status.as_u16()));
        }
        if page.resources.len() > limits.resource_count
            || page
                .warnings
                .iter()
                .any(|w| w == metis_engine::protocol::FILES_LEFT_OUT)
        {
            warnings.push(format!(
                "{} (limit {})",
                metis_engine::protocol::FILES_LEFT_OUT,
                limits.resource_count
            ));
        }
        let mut resources: Vec<_> = page.resources.iter().take(limits.resource_count).collect();
        let document_origin = final_url.origin().ascii_serialization();
        if javascript {
            // Under the shared byte ceiling, a large stylesheet must not starve
            // all classic scripts. This changes fetch priority only: the worker
            // still executes scripts and cascades styles in document order.
            resources.sort_by_key(|resource| !resource.script);
        }
        // Plan sequentially so policy decisions and warnings keep their order,
        // then download the admitted resources concurrently.
        let plan = subresources::plan(&resources, javascript, &resource_base, &policy, &final_url);
        let resource_bytes = limits.resource_bytes;
        let env = subresources::FetchEnv {
            start,
            cache: &self.resource_cache,
            clients: &self.clients,
            cookies: &page_cookies,
            logins: &self.logins,
            document: &final_url,
            document_origin: &document_origin,
            allowed_origin: &allowed_origin,
            resource_bytes,
            limit_mode: limits.mode,
            policy: &policy,
        };
        // Stylesheets are small and block first paint; scripts start after them.
        let mut styles_ready = |styles: Vec<(usize, String)>| {
            if let Some(early) = early.as_mut().filter(|early| !(early.abandoned)()) {
                if let Some(mut shown) =
                    render_preview(&request, &resources, styles, resource_bytes)
                {
                    if status.is_client_error() || status.is_server_error() {
                        shown.warnings.push(format!("HTTP {}", status.as_u16()));
                    }
                    shown.url = final_url.to_string();
                    if shown.validate().is_ok() {
                        crate::trace::line(|| "preview shown; scripts follow".into());
                        (early.show)(shown);
                    }
                }
            }
            if may_prewarm {
                prewarm = start_prewarm(&limits, None);
            }
        };
        let outputs = subresources::download_all(
            &env,
            &resources,
            &plan.jobs,
            preview.then_some(&mut styles_ready as &mut dyn FnMut(_)),
        );
        total = subresources::charge(
            plan,
            &resources,
            outputs,
            &env,
            &mut request,
            &mut warnings,
            total,
        );
        crate::trace::line(|| format!("resources loaded, {total} bytes"));

        if let Some(text) = again
            .take()
            .filter(|_| outgrown(&warnings) && crate::admin::raise(&final_url, &self.limits))
        {
            // Nothing of this page has run yet. What was downloaded is in the cache.
            drop(paired);
            drop(prewarm.map(std::thread::JoinHandle::join));
            self.reader_next = reader;
            return self.render_document(Document::Text(text), width, height, javascript, early);
        }
        // The reader followed a link on the preview: do not spend seconds on its scripts.
        if paired.is_none() && early.as_ref().is_some_and(|early| (early.abandoned)()) {
            drop(prewarm.map(std::thread::JoinHandle::join));
            bail!("Load abandoned");
        }
        let ready = paired.map(|(_, worker)| worker).or_else(|| {
            prewarm
                .and_then(|thread| thread.join().ok())
                .and_then(Result::ok)
        });
        let mut worker = match ready.or(spare) {
            Some(worker) => worker,
            None => crate::worker::Worker::spawn(&request.limits)?,
        };
        {
            let mut budget = resource_bytes.saturating_sub(total);
            let sheets: Vec<(String, url::Url)> = page
                .resources
                .iter()
                .filter(|r| !r.script && request.resources.contains_key(&r.target))
                .filter_map(|r| Some((r.target.clone(), resource_base.join(&r.target).ok()?)))
                .collect();
            let mut fetcher = imports::ImportFetcher {
                client: self.clients.for_document(&final_url, true),
                cookies: &page_cookies,
                policy: &policy,
                cache: &self.resource_cache,
                partition: &document_origin,
                origin: final_url.origin(),
                started: start,
                budget: &mut budget,
                fetched: 0,
                warnings: &mut warnings,
            };
            for (target, base) in sheets {
                if request.style_imports.roots.contains_key(&target) || http_url(&base).is_err() {
                    continue;
                }
                let css = &request.resources[&target];
                if fetcher.discover(
                    &mut worker,
                    css,
                    &base,
                    0,
                    &mut request.style_imports.bodies,
                )? {
                    request.style_imports.roots.insert(target, base.into());
                }
            }
        }
        request.javascript = javascript && is_html;
        request.reader = reader;
        if let Some(time_origin_ms) = time_origin_ms.filter(|_| request.javascript && !redirected) {
            request.navigation_timing = Some(crate::protocol::NavigationTiming {
                time_origin_ms,
                response_start_ms,
                response_end_ms,
                script_start_ms: elapsed_ms(),
            });
        }
        if request.javascript {
            request.storage = self.stored_data(final_url.as_str(), &request.csp);
        }
        // Imported CSS and script bodies, and policies found during discovery,
        // can change eligibility. Recheck before sending storage or running scripts.
        if retained.iter().any(|tab| {
            self.cache
                .get(&tab.key)
                .is_none_or(|page| !crate::worker::can_pair(&page.request, &request))
        }) {
            drop(worker);
            retained.clear();
            worker = crate::worker::Worker::spawn(&request.limits)?;
        }
        crate::trace::line(|| "running scripts and layout".into());
        let mut reply = match worker.render_reply(&request) {
            Ok(reply) => reply,
            // A renderer that died on a script-heavy page still owes the reader the text.
            // One more attempt in a fresh sandbox, without scripts.
            Err(error) if worker.crashed() && request.javascript => {
                drop(worker);
                retained.clear();
                request.javascript = false;
                worker = crate::worker::Worker::spawn(&request.limits)?;
                let Ok(reply) = worker.render_reply(&request) else {
                    return Err(error);
                };
                warnings.push(format!("Scripts turned off for this page. {error:#}"));
                reply
            }
            Err(error) => return Err(error),
        };
        // Read again from the store when this document is rebuilt.
        request.storage = Default::default();

        self.navigation = reply.navigation.take();
        page = reply.page.context("Missing rendered page")?;
        crate::trace::line(|| {
            let (script, layout) = page.timing.unwrap_or_default();
            format!("page ready: scripts started in {script} ms, layout {layout} ms")
        });
        // Meta policies inserted by initial scripts must also constrain broker fetches.
        for policy in &page.policies {
            if !request.csp.contains(policy) {
                if request.csp.len() >= 32 {
                    bail!("Too many document security policies");
                }
                request.csp.push(policy.clone());
            }
        }
        self.active = Some((self.key, worker));
        self.parked = retained;
        warnings.extend(self.record_storage(final_url.as_str(), &request.csp, &reply.storage));
        self.documents += 1;
        self.cache.retain(|(id, _), _| *id != self.key.0);
        self.images.retain(|(id, _), _| *id != self.key.0);
        self.cache.insert(
            self.key,
            Cached {
                history: Default::default(),
                method,
                status,
                challenge,
                request,
                url: final_url.to_string(),
                warnings: warnings.clone(),
                script_http_requests: 0,
                module_requests: 0,
                script_http_bytes: Default::default(),
                dynamic_script_bytes: Default::default(),
                document: self.documents,
                outgrown: false,
                script_realm: 0,
                script_posts: Default::default(),
            },
        );
        while self.cache.len() > 5 {
            self.cache.pop_first();
        }
        page.warnings.extend(warnings);
        page.url = final_url.into();
        page.validate()?;
        Ok(Outcome::Page(Box::new(page)))
    }
}

/// Words a page needs before it is worth showing ahead of its scripts.
const PREVIEW_WORDS: usize = 40;

/// Longest a preview may take. The finished page is laid out all over again, so a slow
/// preview would delay it by about as much as it brings the first text forward.
const PREVIEW_DEADLINE_MS: u64 = 700;

/// Have a renderer compile its built-in libraries on another thread, starting one if needed.
fn start_prewarm(
    limits: &crate::limits::Limits,
    worker: Option<crate::worker::Worker>,
) -> Option<std::thread::JoinHandle<Result<crate::worker::Worker>>> {
    let mut worker = match worker {
        Some(worker) => worker,
        None => crate::worker::Worker::spawn(limits).ok()?,
    };
    let limits = limits.clone();
    Some(std::thread::spawn(move || {
        worker.prepare(&limits)?;
        Ok(worker)
    }))
}

/// The document with its stylesheets and without scripts, if there is enough to read.
/// Best effort: any failure leaves the reader waiting for the finished page, as before.
fn render_preview(
    request: &RenderRequest,
    resources: &[&crate::engine::Resource],
    styles: Vec<(usize, String)>,
    mut room: usize,
) -> Option<Page> {
    let mut preview = request.clone();
    preview.javascript = false;
    preview.limits.worker_timeout_ms = PREVIEW_DEADLINE_MS;
    for (index, body) in styles {
        if let Some(left) = room.checked_sub(body.len()) {
            room = left;
            preview
                .resources
                .insert(resources[index].target.clone(), body);
        }
    }
    let page = crate::render_request(&preview).ok()?;
    let words = page
        .lines
        .iter()
        .flat_map(|line| line.split_whitespace())
        .filter(|word| word.chars().any(char::is_alphabetic))
        .take(PREVIEW_WORDS)
        .count();
    (words == PREVIEW_WORDS).then_some(page)
}

/// Script bytes from which a script failure says more about the budget than about the page.
const LARGE_SITE: usize = 256 * 1024;

/// The box layout, while it is not yet the default.
pub(crate) fn new_layout() -> bool {
    std::env::var("METIS_LAYOUT").is_ok_and(|value| value == "new")
}

/// The page lost a script or stylesheet to the byte budget.
fn outgrown(warnings: &[String]) -> bool {
    warnings.iter().any(|warning| {
        warning == "Resource budget reached"
            || warning.contains("exceeds byte limit") && warning.contains("mode: standard")
    })
}

impl Broker {
    /// The selected page needed more than its Standard budget after it was shown, and the next
    /// load of its site gets the Expanded one. True at most once per site.
    pub fn raise_outgrown(&mut self, page: Option<&Page>) -> bool {
        let Some(cached) = self.cache.get(&self.key) else {
            return false;
        };
        let request = &cached.request;
        let added = cached
            .dynamic_script_bytes
            .load(std::sync::atomic::Ordering::Relaxed);
        let scripts = request
            .script_sources
            .values()
            .map(String::len)
            .sum::<usize>()
            + added;
        // Stylesheets come out of the same allowance as the scripts a page adds.
        let loaded = request.resource_size() + added;
        let failed = page.is_some_and(|page| page.script_failed) && scripts >= LARGE_SITE;
        // Nothing to read, and files of the page were not asked for at all.
        let short = page.is_some_and(|page| {
            let left = metis_engine::protocol::FILES_LEFT_OUT;
            super::diagnose::blank(page) && page.warnings.iter().any(|w| w.starts_with(left))
        });
        cached.method == reqwest::Method::GET
            && request.limits.mode == crate::limits::ResourceMode::Standard
            && (failed || short || cached.outgrown || loaded > request.limits.resource_bytes)
            && url::Url::parse(&cached.url).is_ok_and(|url| crate::admin::raise(&url, &self.limits))
    }
}
