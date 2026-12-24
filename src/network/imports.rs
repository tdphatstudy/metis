//! Request only the stylesheet references discovered in the sandbox.
use super::{
    guarded, http_url, read_active, same_origin_redirects, Exchange, RESOURCE_CEILING, STALL,
};
use crate::protocol::{MAX_IMPORT_DEPTH, MAX_STYLE_IMPORTS};
use anyhow::Result;
use std::collections::BTreeMap;

pub(super) struct ImportFetcher<'a> {
    pub(super) client: &'a reqwest::blocking::Client,
    pub(super) cookies: &'a std::sync::Arc<crate::cookies::Jar>,
    pub(super) policy: &'a crate::csp::Policy,
    pub(super) cache: &'a crate::resource_cache::Cache,
    pub(super) partition: &'a str,
    pub(super) origin: url::Origin,
    pub(super) started: std::time::Instant,
    pub(super) budget: &'a mut usize,
    pub(super) fetched: usize,
    pub(super) warnings: &'a mut Vec<String>,
}
impl ImportFetcher<'_> {
    pub(super) fn discover(
        &mut self,
        worker: &mut crate::worker::Worker,
        css: &str,
        base: &url::Url,
        depth: usize,
        bodies: &mut BTreeMap<String, String>,
    ) -> Result<bool> {
        if depth >= MAX_IMPORT_DEPTH
            || self.fetched >= MAX_STYLE_IMPORTS
            || *self.budget == 0
            || self.started.elapsed() >= RESOURCE_CEILING
        {
            return Ok(false);
        }
        let targets = worker.scan_stylesheet(css)?;
        let has_imports = !targets.is_empty();
        for name in targets {
            if self.fetched >= MAX_STYLE_IMPORTS {
                break;
            }
            let Ok(target) = base.join(&name) else {
                continue;
            };
            if bodies.contains_key(target.as_str()) {
                continue;
            }
            let Some(body) = self.fetch(&target) else {
                continue;
            };
            // Reserve the address before recursing to stop cycles.
            bodies.insert(target.to_string(), String::new());
            self.discover(worker, &body, &target, depth + 1, bodies)?;
            bodies.insert(target.into(), body);
        }
        Ok(has_imports)
    }

    fn fetch(&mut self, target: &url::Url) -> Option<String> {
        let asked = std::time::Instant::now();
        let body = self.load(target);
        crate::trace::line(|| {
            let took = asked.elapsed().as_millis();
            match &body {
                Some(body) => format!("@import {} bytes in {took} ms {target}", body.len()),
                None => format!("@import not loaded after {took} ms {target}"),
            }
        });
        body
    }

    fn load(&mut self, target: &url::Url) -> Option<String> {
        if target.origin() != self.origin || http_url(target).is_err() {
            self.warnings
                .push("Cross-origin stylesheet blocked".to_string());
            return None;
        }
        if !self.policy.resource_integrity(target, false, None, None) {
            self.warnings.push("Resource blocked by CSP".to_string());
            return None;
        }
        self.fetched += 1;
        let remaining = RESOURCE_CEILING.saturating_sub(self.started.elapsed());
        if remaining.is_zero() || *self.budget == 0 {
            return None;
        }
        let now = crate::resource_cache::unix_now();
        if let crate::resource_cache::Lookup::Fresh(entry) =
            self.cache.lookup(self.partition, target.as_str(), now)
        {
            if entry.meta.mime == "text/css" && entry.body.len() <= *self.budget {
                *self.budget -= entry.body.len();
                return Some(entry.body);
            }
        }
        let request = Exchange::new(self.client, reqwest::Method::GET, target.clone(), remaining)
            .cookies(self.cookies.clone())
            .follow(same_origin_redirects(&self.origin));
        let limit = *self.budget;
        let fetched = guarded(STALL, move |activity| -> Result<_> {
            activity.touch();
            let response = request.send()?.response.error_for_status()?;
            let mime = response
                .headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let meta = crate::resource_cache::policy(
                response.headers(),
                crate::resource_cache::unix_now(),
            );
            let mut used = 0;
            let body = read_active(response, limit, &mut used, Some(activity), None)?;
            Ok((mime, meta, body, used))
        })
        .ok()?;
        let (mime, meta, body, used) = match fetched {
            Ok(value) => value,
            Err(_) => {
                self.warnings
                    .push("Subresource unavailable (stylesheet): @import failed".to_string());
                return None;
            }
        };
        *self.budget = self.budget.saturating_sub(used);
        if mime != "text/css" {
            self.warnings
                .push("Subresource unavailable (stylesheet): @import type blocked".to_string());
            return None;
        }
        if let Some(meta) = meta {
            self.cache
                .store(self.partition, target.as_str(), &meta, &body);
        }
        Some(body)
    }
}
