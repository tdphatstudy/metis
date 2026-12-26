//! Subresource handling for one document: plan which stylesheets and scripts may be fetched,
//! download them concurrently, then charge the shared byte budget in document order.
use super::*;

/// One planned step, kept in document order so warnings and downloads stay interleaved.
pub(super) enum Step {
    Warn(String),
    Fetch(usize),
}

/// A download to run: the resource's index, its resolved address, and whether it crosses origins.
pub(super) type Job = (usize, url::Url, bool);

/// The ordered steps of a document's subresources and the downloads they ask for.
pub(super) struct Plan {
    pub(super) steps: Vec<Step>,
    pub(super) jobs: Vec<Job>,
}

/// What a download needs to know about the document that asked for it.
pub(super) struct FetchEnv<'a> {
    pub(super) start: std::time::Instant,
    pub(super) cache: &'a crate::resource_cache::Cache,
    pub(super) clients: &'a exchange::Clients,
    pub(super) cookies: &'a Arc<crate::cookies::Jar>,
    pub(super) logins: &'a Arc<auth::Credentials>,
    pub(super) document: &'a url::Url,
    pub(super) document_origin: &'a str,
    pub(super) allowed_origin: &'a url::Origin,
    pub(super) resource_bytes: usize,
    pub(super) limit_mode: crate::limits::ResourceMode,
    pub(super) policy: &'a crate::csp::Policy,
}

/// Plan sequentially so policy decisions and warnings keep their order; the admitted
/// resources are downloaded concurrently afterwards.
pub(super) fn plan(
    resources: &[&crate::engine::Resource],
    javascript: bool,
    resource_base: &url::Url,
    policy: &crate::csp::Policy,
    final_url: &url::Url,
) -> Plan {
    let mut steps = Vec::new();
    let mut jobs: Vec<Job> = Vec::new();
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
                && (resource.use_credentials
                    || (final_url.scheme() == "https" && target.scheme() != "https")
                    || private_network_blocked(final_url, &target)))
        {
            let kind = if resource.script {
                "script"
            } else {
                "stylesheet"
            };
            steps.push(Step::Warn(format!("Cross-origin {kind} blocked")));
            continue;
        }
        // Said nothing about: a page has many of these and reads well without them.
        if cross_origin && resource.script && crate::blocklist::blocked(&target, !resource.cors) {
            continue;
        }
        // Before the cache is asked: a stored copy must not outlive a new policy.
        if let Err(error) = crate::admin::policy().check(&target) {
            steps.push(Step::Warn(error.to_string()));
            continue;
        }
        if !planned.insert((&resource.target, resource.script, &resource.integrity)) {
            continue;
        }
        steps.push(Step::Fetch(jobs.len()));
        jobs.push((index, target, cross_origin));
    }
    Plan { steps, jobs }
}

/// Told the job index and body of every stylesheet that arrived.
pub(super) type StylesReady<'a> = &'a mut dyn FnMut(Vec<(usize, String)>);

/// Download every planned job on a few threads. Results come back by job index.
/// `styles_ready` runs on this thread once every stylesheet has arrived, while
/// scripts are still downloading.
pub(super) fn download_all(
    env: &FetchEnv<'_>,
    resources: &[&crate::engine::Resource],
    jobs: &[Job],
    styles_ready: Option<StylesReady<'_>>,
) -> Vec<Fetched> {
    let resource_bytes = env.resource_bytes;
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
        // only four at the 24 MB expanded one.
        let workers = (96_000_000 / resource_bytes.max(1)).clamp(1, 6);
        let (style_done, styles_done) = std::sync::mpsc::channel();
        let (next_job, dispatch, outputs) = (&next_job, &dispatch, &outputs);
        for _ in 0..jobs.len().min(workers) {
            let style_done = style_done.clone();
            scope.spawn(move || loop {
                let slot = next_job.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&index) = dispatch.get(slot) else {
                    break;
                };
                let (resource_index, target, cross_origin) = &jobs[index];
                let resource = &resources[*resource_index];
                let cross_origin = *cross_origin;
                let asked = std::time::Instant::now();
                let (result, consumed) = fetch_resource(env, resource, target, cross_origin);
                crate::trace::line(|| {
                    let kind = if resource.script { "script" } else { "style" };
                    let took = asked.elapsed().as_millis();
                    match &result {
                        Ok(body) => {
                            format!("{kind} {} bytes in {took} ms {target}", body.len())
                        }
                        Err(error) => format!("{kind} failed in {took} ms {target}: {error:#}"),
                    }
                });
                let mut outputs = outputs.lock().expect("fetch results");
                outputs[index] = Some((result, consumed));
                bound_completed_downloads(&mut outputs, resource_bytes);
                if !resource.script {
                    // Nobody may be waiting.
                    let _ = style_done.send(());
                }
            });
        }
        // A worker that died drops its sender, so this cannot wait forever.
        drop(style_done);
        let Some(styles_ready) = styles_ready else {
            return;
        };
        let style_jobs = jobs.iter().filter(|job| !resources[job.0].script).count();
        for _ in 0..style_jobs {
            if styles_done.recv().is_err() {
                return;
            }
        }
        let styles = outputs
            .lock()
            .expect("fetch results")
            .iter()
            .enumerate()
            .filter(|(index, _)| !resources[jobs[*index].0].script)
            .filter_map(|(index, output)| match output {
                Some((Ok(body), _)) => Some((jobs[index].0, body.clone())),
                _ => None,
            })
            .collect();
        styles_ready(styles);
    });
    outputs.into_inner().expect("fetch results")
}

/// One download: the body (or why not) and how many bytes it counted against the budget.
fn fetch_resource(
    env: &FetchEnv<'_>,
    resource: &crate::engine::Resource,
    target: &url::Url,
    cross_origin: bool,
) -> (Result<String>, usize) {
    let FetchEnv {
        start,
        cache: resource_cache,
        clients,
        cookies,
        logins,
        document,
        document_origin,
        allowed_origin,
        resource_bytes,
        policy,
        ..
    } = env;
    let (start, resource_bytes, cookies) = (*start, *resource_bytes, *cookies);
    let mut consumed = 0;
    let result = (|| -> Result<String> {
        let remaining = RESOURCE_CEILING.saturating_sub(start.elapsed());
        if remaining.is_zero() {
            bail!("Document resource deadline exceeded");
        }
        let now = crate::resource_cache::unix_now();
        // Scripts and stylesheets named without `crossorigin` load as on the web:
        // no cookies, no Origin, and no permission needed, because page
        // scripts cannot read them. They are cached apart from responses
        // that did grant access.
        let needs_grant = cross_origin && (resource.cors || resource.integrity.is_some());
        // Such a script may be somewhere else than its address says.
        let moves = cross_origin && !needs_grant && resource.script;
        let kind = if resource.script {
            "script"
        } else {
            "stylesheet"
        };
        let cache_key = if cross_origin && !needs_grant {
            format!("no-cors {target}")
        } else {
            target.to_string()
        };
        let cache_key = cache_key.as_str();
        let looked_up = resource_cache.lookup(document_origin, cache_key, now);
        let check_mime = |mime: &str| -> Result<()> {
            if resource.script && !super::transfer::javascript_mime(mime) {
                bail!("Script MIME type blocked");
            }
            if !resource.script && !mime.eq_ignore_ascii_case("text/css") {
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
        let from_cache =
            |entry: &crate::resource_cache::Entry, consumed: &mut usize| -> Result<()> {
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
        let client = clients.for_document(document, !cross_origin);
        let mut outgoing = Exchange::new(client, reqwest::Method::GET, target.clone(), remaining);
        if needs_grant {
            outgoing = outgoing.header(reqwest::header::ORIGIN, document_origin)?;
        }
        // Another origin's redirect is never followed.
        if !cross_origin {
            outgoing = outgoing
                .cookies(cookies.clone())
                .logins((*logins).clone())
                .follow(same_origin_redirects(allowed_origin));
        }
        if moves {
            let (document, policy) = ((*document).clone(), (*policy).clone());
            let (nonce, integrity) = (resource.nonce.clone(), resource.integrity.clone());
            outgoing = outgoing.follow(move |next| {
                foreign_hop(&document, next)?;
                if !policy.resource_integrity(next, true, nonce.as_deref(), integrity.as_deref()) {
                    bail!("Resource blocked by CSP");
                }
                Ok(())
            });
        }
        if let Some(entry) = &stale {
            if let Some(etag) = &entry.meta.etag {
                outgoing = outgoing.header(reqwest::header::IF_NONE_MATCH, etag)?;
            }
            if let Some(modified) = &entry.meta.last_modified {
                outgoing = outgoing.header(reqwest::header::IF_MODIFIED_SINCE, modified)?;
            }
        }
        let response = guarded(STALL, move |activity| {
            activity.touch();
            outgoing.send()
        })??
        .response;
        if let (Some(entry), reqwest::StatusCode::NOT_MODIFIED) = (stale, response.status()) {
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
                    resource_cache.refresh(document_origin, cache_key, &meta, &entry.body);
                    return Ok(entry.body);
                }
                consumed = 0;
            }
            bail!("Resource revalidation failed");
        }
        let response = response.error_for_status()?;
        if !moves && response.url().origin() != expected_origin {
            bail!("Cross-origin resource redirect blocked");
        }
        if cross_origin
            && !needs_grant
            && !super::transfer::resource_policy_allows(
                response.headers(),
                document,
                response.url(),
            )
        {
            bail!("Cross-origin {kind} refused by its server");
        }
        if cross_origin {
            if response.status().is_redirection() {
                bail!("Cross-origin {kind} redirect blocked");
            }
            if needs_grant && !cors_grants_origin(response.headers(), document_origin) {
                bail!("CORS {kind} response denied");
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
        let store_meta = (response.status() == reqwest::StatusCode::OK
            && !(moves && response.url() != target))
            .then(|| {
                crate::resource_cache::policy(response.headers(), crate::resource_cache::unix_now())
            })
            .flatten();
        // Concurrent downloads cannot know the final shared total, so
        // each may use the whole budget; the ordered pass below
        // enforces the shared limit and keeps script priority.
        let available = resource_bytes;
        let (read, used) = guarded(STALL, move |activity| {
            let mut used = 0;
            let read = read_active(response, available, &mut used, Some(activity), None);
            (read, used)
        })?;
        consumed = used;
        let body = read?;
        check_integrity(&body)?;
        if let Some(meta) = store_meta {
            resource_cache.store(document_origin, cache_key, &meta, &body);
        }
        Ok(body)
    })();
    (result, consumed)
}

/// Consume the downloads in document order, charging the shared byte budget and
/// turning failures into page warnings. Returns the bytes used so far.
pub(super) fn charge(
    plan: Plan,
    resources: &[&crate::engine::Resource],
    mut outputs: Vec<Fetched>,
    env: &FetchEnv<'_>,
    request: &mut RenderRequest,
    warnings: &mut Vec<String>,
    mut total: usize,
) -> usize {
    let Plan { steps, jobs } = plan;
    let limit_mode = env.limit_mode;
    let (start, resource_bytes) = (env.start, env.resource_bytes);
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
                let sources = if resource.script {
                    &mut request.script_sources
                } else {
                    &mut request.resources
                };
                sources.insert(resource.target.clone(), body);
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
    total
}
