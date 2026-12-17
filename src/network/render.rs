use super::*;

impl Broker {
    pub(super) fn render_document(
        &mut self,
        document: Document,
        width: usize,
        height: usize,
        javascript: bool,
    ) -> Result<Outcome> {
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
        let document::Text {
            html,
            is_html,
            headers,
            final_url,
            status,
            redirected,
            navigation_start,
            time_origin_ms,
            response_start_ms,
            response_end_ms,
        } = *text;
        let elapsed_ms = || navigation_start.elapsed().as_millis().min(120_000) as u32;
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
        let mut request = RenderRequest {
            version: 1,
            html,
            width,
            javascript: false,
            style_imports: Default::default(),
            resources: Default::default(),
            limits: self.limits.clone(),
            base_url: final_url.to_string(),
            csp: headers.clone(),
            navigation_timing: None,
        };
        // MIME admission and the bounded document read above preserve the old
        // realm for rejected targets, attachments and failed network reads.
        // Once a replacement document is admitted, reap its worker before the
        // discovery pass so the broker never owns two live renderer processes.
        self.suspend();
        let mut page = crate::render_request(&request)?;
        // Standard mode only: start the script worker now and let it compile its libraries
        // while the subresources download. The discovery worker has already exited, so at
        // most one renderer is alive. Expanded mode keeps its memory peak as it was. Any
        // failure here only means the worker is started later, as before. The process is
        // started on this thread: the sandbox ends it when the thread that started it exits,
        // so only the compiling, which waits for the worker, runs on another thread.
        let prewarm = (javascript
            && is_html
            && self.limits.mode == crate::limits::ResourceMode::Standard
            && crate::worker::may_run_script(&request.html))
        .then(|| crate::worker::Worker::spawn(&self.limits).ok())
        .flatten()
        .map(|mut worker| {
            let limits = self.limits.clone();
            std::thread::spawn(move || -> Result<crate::worker::Worker> {
                worker.prepare(&limits)?;
                Ok(worker)
            })
        });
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
        let mut warnings = Vec::new();
        if status.is_client_error() || status.is_server_error() {
            warnings.push(format!("HTTP {}", status.as_u16()));
        }
        let mut resources: Vec<_> = page
            .resources
            .iter()
            .take(self.limits.resource_count)
            .collect();
        let document_origin = final_url.origin().ascii_serialization();
        if javascript {
            // Under the shared byte ceiling, a large stylesheet must not starve
            // all classic scripts. This changes fetch priority only: the worker
            // still executes scripts and cascades styles in document order.
            resources.sort_by_key(|resource| !resource.script);
        }
        // Plan sequentially so policy decisions and warnings keep their order,
        // then download the admitted resources concurrently.
        enum Step {
            Warn(String),
            Fetch(usize),
        }
        let mut steps = Vec::new();
        let mut jobs: Vec<(usize, url::Url, bool)> = Vec::new();
        let mut planned = std::collections::HashSet::new();
        for (index, resource) in resources.iter().enumerate() {
            if resource.script && !javascript {
                continue;
            }
            let target = match resource_base.join(&resource.target) {
                Ok(u) => u,
                Err(_) => continue,
            };
            if !policy.resource_integrity(
                &target,
                resource.script,
                resource.nonce.as_deref(),
                resource.integrity.as_deref(),
            ) {
                steps.push(Step::Warn("Resource blocked by CSP".into()));
                continue;
            }
            let cross_origin = target.origin() != final_url.origin();
            if http_url(&target).is_err()
                || (cross_origin
                    && (resource.script
                        || resource.use_credentials
                        || (final_url.scheme() == "https" && target.scheme() != "https")))
            {
                let kind = if resource.script {
                    "script"
                } else {
                    "stylesheet"
                };
                steps.push(Step::Warn(format!("Cross-origin {kind} blocked")));
                continue;
            }
            if !planned.insert((&resource.target, resource.script, &resource.integrity)) {
                continue;
            }
            steps.push(Step::Fetch(jobs.len()));
            jobs.push((index, target, cross_origin));
        }
        let (clients, cookies) = (&self.clients, &page_cookies);
        let resource_cache = &self.resource_cache;
        let resource_bytes = self.limits.resource_bytes;
        let limit_mode = self.limits.mode;
        let next_job = std::sync::atomic::AtomicUsize::new(0);
        // Stylesheets are small and block first paint; start them before scripts so
        // a multi-megabyte script cannot occupy every worker until the document
        // deadline expires. Results are still consumed in document order below.
        let dispatch = dispatch_order(
            &jobs
                .iter()
                .map(|job| resources[job.0].script)
                .collect::<Vec<_>>(),
        );
        let outputs: std::sync::Mutex<Vec<Fetched>> =
            std::sync::Mutex::new((0..jobs.len()).map(|_| None).collect());
        std::thread::scope(|scope| {
            // Each download may buffer up to the whole budget, so bound the bytes
            // that can be in flight: six workers at the 2 MB standard budget, but
            // only two at the 24 MB expanded one.
            let workers = (48_000_000 / resource_bytes.max(1)).clamp(1, 6);
            for _ in 0..jobs.len().min(workers) {
                scope.spawn(|| loop {
                    let slot = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&index) = dispatch.get(slot) else {
                        break;
                    };
                    let (resource_index, target, cross_origin) = &jobs[index];
                    let resource = &resources[*resource_index];
                    let cross_origin = *cross_origin;
                    let mut consumed = 0;
                    let result = (|| -> Result<String> {
                        let remaining = RESOURCE_CEILING.saturating_sub(start.elapsed());
                        if remaining.is_zero() {
                            bail!("Document resource deadline exceeded");
                        }
                        let now = crate::resource_cache::unix_now();
                        // Stylesheets linked without `crossorigin` load as on the web:
                        // no cookies, no Origin, and no permission needed, because page
                        // scripts cannot read them. They are cached apart from responses
                        // that did grant access.
                        let needs_grant =
                            cross_origin && (resource.cors || resource.integrity.is_some());
                        let cache_key = if cross_origin && !needs_grant {
                            format!("no-cors {target}")
                        } else {
                            target.to_string()
                        };
                        let cache_key = cache_key.as_str();
                        let looked_up = resource_cache.lookup(&document_origin, cache_key, now);
                        let check_mime = |mime: &str| -> Result<()> {
                            if resource.script
                                && !matches!(
                                    mime,
                                    "text/javascript"
                                        | "application/javascript"
                                        | "application/ecmascript"
                                        | "text/ecmascript"
                                )
                            {
                                bail!("Script MIME type blocked");
                            }
                            if !resource.script && mime != "text/css" {
                                bail!("Stylesheet MIME type blocked");
                            }
                            Ok(())
                        };
                        let check_integrity = |body: &str| -> Result<()> {
                            if resource
                                .integrity
                                .as_ref()
                                .is_some_and(|s| !crate::csp::integrity_matches(s, body))
                            {
                                bail!("Resource integrity mismatch");
                            }
                            Ok(())
                        };
                        let from_cache = |entry: &crate::resource_cache::Entry,
                                          consumed: &mut usize|
                         -> Result<()> {
                            check_mime(&entry.meta.mime)?;
                            *consumed = entry.body.len().min(resource_bytes);
                            if entry.body.len() > resource_bytes {
                                bail!("Resource exceeds byte limit");
                            }
                            check_integrity(&entry.body)
                        };
                        let stale = match looked_up {
                            crate::resource_cache::Lookup::Fresh(entry) => {
                                if from_cache(&entry, &mut consumed).is_ok() {
                                    return Ok(entry.body);
                                }
                                consumed = 0;
                                None
                            }
                            crate::resource_cache::Lookup::Stale(entry) => Some(entry),
                            crate::resource_cache::Lookup::Miss => None,
                        };
                        let expected_origin = target.origin();
                        let client = if cross_origin {
                            &clients.anonymous
                        } else {
                            &clients.site
                        };
                        let mut outgoing =
                            Exchange::new(client, reqwest::Method::GET, target.clone(), remaining);
                        if needs_grant {
                            outgoing =
                                outgoing.header(reqwest::header::ORIGIN, &document_origin)?;
                        }
                        // Another origin's redirect is never followed.
                        if !cross_origin {
                            outgoing = outgoing
                                .cookies(cookies.clone())
                                .follow(same_origin_redirects(&allowed_origin));
                        }
                        if let Some(entry) = &stale {
                            if let Some(etag) = &entry.meta.etag {
                                outgoing = outgoing.header(reqwest::header::IF_NONE_MATCH, etag)?;
                            }
                            if let Some(modified) = &entry.meta.last_modified {
                                outgoing = outgoing
                                    .header(reqwest::header::IF_MODIFIED_SINCE, modified)?;
                            }
                        }
                        let response = guarded(STALL, move |activity| {
                            activity.touch();
                            outgoing.send()
                        })??
                        .response;
                        if let (Some(entry), reqwest::StatusCode::NOT_MODIFIED) =
                            (stale, response.status())
                        {
                            if response.url().origin() == expected_origin {
                                let mut meta = crate::resource_cache::policy(
                                    response.headers(),
                                    crate::resource_cache::unix_now(),
                                )
                                .unwrap_or_else(|| entry.meta.clone());
                                meta.mime = entry.meta.mime.clone();
                                meta.etag = meta.etag.or_else(|| entry.meta.etag.clone());
                                meta.last_modified = meta
                                    .last_modified
                                    .or_else(|| entry.meta.last_modified.clone());
                                if from_cache(&entry, &mut consumed).is_ok() {
                                    resource_cache.refresh(
                                        &document_origin,
                                        cache_key,
                                        &meta,
                                        &entry.body,
                                    );
                                    return Ok(entry.body);
                                }
                                consumed = 0;
                            }
                            bail!("Resource revalidation failed");
                        }
                        let response = response.error_for_status()?;
                        if response.url().origin() != expected_origin {
                            bail!("Cross-origin resource redirect blocked");
                        }
                        if cross_origin {
                            if response.status().is_redirection() {
                                bail!("Cross-origin stylesheet redirect blocked");
                            }
                            if needs_grant
                                && !cors_grants_origin(response.headers(), &document_origin)
                            {
                                bail!("CORS stylesheet response denied");
                            }
                        }
                        let mime = response
                            .headers()
                            .get("content-type")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("")
                            .split(';')
                            .next()
                            .unwrap_or("")
                            .trim();
                        check_mime(mime)?;
                        let store_meta = (response.status() == reqwest::StatusCode::OK)
                            .then(|| {
                                crate::resource_cache::policy(
                                    response.headers(),
                                    crate::resource_cache::unix_now(),
                                )
                            })
                            .flatten();
                        // Concurrent downloads cannot know the final shared total, so
                        // each may use the whole budget; the ordered pass below
                        // enforces the shared limit and keeps script priority.
                        let available = resource_bytes;
                        let (read, used) = guarded(STALL, move |activity| {
                            let mut used = 0;
                            let read =
                                read_active(response, available, &mut used, Some(activity), None);
                            (read, used)
                        })?;
                        consumed = used;
                        let body = read?;
                        check_integrity(&body)?;
                        if let Some(meta) = store_meta {
                            resource_cache.store(&document_origin, cache_key, &meta, &body);
                        }
                        Ok(body)
                    })();
                    let mut outputs = outputs.lock().expect("fetch results");
                    outputs[index] = Some((result, consumed));
                    bound_completed_downloads(&mut outputs, resource_bytes);
                });
            }
        });
        let mut outputs = outputs.into_inner().expect("fetch results");
        for step in steps {
            let index = match step {
                Step::Warn(message) => {
                    warnings.push(message);
                    continue;
                }
                Step::Fetch(index) => index,
            };
            if start.elapsed() > RESOURCE_CEILING + std::time::Duration::from_secs(5)
                || total >= resource_bytes
            {
                warnings.push("Resource budget reached".into());
                break;
            }
            let resource = &resources[jobs[index].0];
            let (result, consumed) = outputs[index].take().expect("download finished");
            let remaining_budget = resource_bytes - total;
            total += consumed;
            let result = result
                .map_err(|error| {
                    let detail = error.to_string();
                    if matches!(
                        detail.as_str(),
                        "Resource exceeds byte limit" | "Decoded resource exceeds byte limit"
                    ) {
                        anyhow::anyhow!(
                            "{detail} (remaining: {remaining_budget} bytes; shared limit: {resource_bytes} bytes; mode: {limit_mode})"
                        )
                    } else {
                        error
                    }
                })
                .and_then(|body| {
                    if consumed > remaining_budget {
                        bail!(
                            "Resource exceeds byte limit (remaining: {remaining_budget} bytes; shared limit: {resource_bytes} bytes; mode: {limit_mode})"
                        )
                    }
                    Ok(body)
                });
            match result {
                Ok(body) => {
                    request.resources.insert(resource.target.clone(), body);
                }
                Err(error) => {
                    // reqwest errors may contain full URLs (including credentials
                    // or query tokens). Keep transport diagnostics independent of URLs.
                    let detail = if let Some(detail) = transport_failure(&error) {
                        detail
                    } else {
                        error
                            .to_string()
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(180)
                            .collect()
                    };
                    let kind = if resource.script {
                        "script"
                    } else {
                        "stylesheet"
                    };
                    warnings.push(format!("Subresource unavailable ({kind}): {detail}"));
                }
            }
        }
        drop(outputs);
        let mut worker = match prewarm
            .and_then(|thread| thread.join().ok())
            .and_then(Result::ok)
        {
            Some(worker) if worker.healthy() => worker,
            _ => crate::worker::Worker::spawn(&request.limits)?,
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
                client: &self.clients.site,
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
        if let Some(time_origin_ms) = time_origin_ms.filter(|_| request.javascript && !redirected) {
            request.navigation_timing = Some(crate::protocol::NavigationTiming {
                time_origin_ms,
                response_start_ms,
                response_end_ms,
                script_start_ms: elapsed_ms(),
            });
        }
        let mut reply = worker.render_reply(&request)?;
        self.navigation = reply.navigation.take();
        page = reply.page.context("Missing rendered page")?;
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
        self.documents += 1;
        self.cache.retain(|(id, _), _| *id != self.key.0);
        self.images.retain(|(id, _), _| *id != self.key.0);
        self.cache.insert(
            self.key,
            Cached {
                request,
                url: final_url.to_string(),
                warnings: warnings.clone(),
                script_http_requests: 0,
                module_requests: 0,
                script_http_bytes: Default::default(),
                dynamic_script_bytes: Default::default(),
                document: self.documents,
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
