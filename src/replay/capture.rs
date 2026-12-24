//! Anonymous broker for explicitly requested development corpus downloads.
//! No profile, cookies, uploads or redirects to local networks. Parsing is
//! delegated to the same sandbox as offline replay.
use super::{dispatch, guard, load_cache, read_file, Job, Limits, Operation, MODE};
use anyhow::{ensure, Context, Result};
use reqwest::blocking::Client;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::Read,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
use url::Url;

/// Clean up only scratch directories created by this invocation.
struct Staging(std::path::PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn public(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host_str().is_some()
        && url.as_str().len() <= 8192
        && url.username().is_empty()
        && url.password().is_none()
        && !guard::is_private_host(url)
}

struct Capture {
    client: Client,
    remaining: usize,
    requests: usize,
    start: Instant,
}

impl Capture {
    fn new() -> Result<Self> {
        let client = Client::builder()
            .no_proxy()
            .dns_resolver(Arc::new(guard::Names { public_only: true }))
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .user_agent("Mozilla/5.0 Metis/0.1")
            .build()?;
        Ok(Self {
            client,
            remaining: Limits::expanded().resource_bytes,
            requests: 0,
            start: Instant::now(),
        })
    }

    fn get(&mut self, base: &Url, target: &str, limit: usize) -> Option<String> {
        if target.len() > 8192 || target.chars().any(char::is_control) {
            return None;
        }
        let mut url = base.join(target).ok()?;
        let limit = self.remaining.min(limit);
        for _ in 0..5 {
            if !public(&url)
                || limit == 0
                || self.requests >= 128
                || self.start.elapsed() >= Duration::from_secs(180)
            {
                return None;
            }
            self.requests += 1;
            let response = self.client.get(url.clone()).send().ok()?;
            if response.status().is_redirection() {
                let location = response.headers().get("location")?.to_str().ok()?;
                url = url.join(location).ok()?;
                continue;
            }
            if !response.status().is_success() {
                return None;
            }
            let mut bytes = Vec::new();
            response
                .take(limit as u64 + 1)
                .read_to_end(&mut bytes)
                .ok()?;
            self.remaining = self.remaining.saturating_sub(bytes.len());
            if bytes.len() > limit {
                return None;
            }
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        None
    }

    fn imports(
        &mut self,
        root: &Url,
        url: &Url,
        css: &str,
        depth: usize,
        bodies: &mut BTreeMap<String, String>,
    ) -> Result<()> {
        if depth == metis_engine::protocol::MAX_IMPORT_DEPTH {
            return Ok(());
        }
        let mut job = Job::new(Operation::Imports, url.as_str());
        job.document.html = css.to_owned();
        for name in dispatch(&job)?.styles {
            let Ok(next) = url.join(&name) else { continue };
            if bodies.len() == metis_engine::protocol::MAX_STYLE_IMPORTS {
                break;
            }
            if next.origin() != root.origin() || bodies.contains_key(next.as_str()) {
                continue;
            }
            if let Some(body) = self.get(url, &name, MODE.page_bytes_ceiling()) {
                bodies.insert(next.to_string(), String::new());
                self.imports(root, &next, &body, depth + 1, bodies)?;
                bodies.insert(next.into(), body);
            }
        }
        Ok(())
    }

    fn expand(&mut self, root: &Url, css: String) -> Result<String> {
        let mut job = Job::new(Operation::Expand, root.as_str());
        self.imports(root, root, &css, 0, &mut job.document.style_imports.bodies)?;
        if job.document.style_imports.bodies.is_empty() {
            return Ok(css);
        }
        job.document
            .style_imports
            .roots
            .insert(root.to_string(), root.to_string());
        job.document.resources.insert(root.to_string(), css);
        Ok(dispatch(&job)?.text)
    }
}

fn put(cache: &Path, index: usize, base: &Url, target: &str, mime: &str, body: &str) -> Result<()> {
    ensure!(
        !target.chars().any(char::is_control),
        "Invalid resource key"
    );
    let header = format!(
        "METIS-RC1\n{base}\n{target}\n{mime}\n\n\n1828416301\n{}\n",
        body.len()
    );
    fs::write(cache.join(format!("{index}.rc")), header + body)?;
    Ok(())
}

fn reinline(capture: &mut Capture, base: &Url, site: &Path) -> Result<()> {
    for cache in [site.join("cache"), site.join("cache_js")] {
        if !cache.exists() {
            continue;
        }
        for entry in fs::read_dir(&cache)? {
            let path = entry?.path();
            if path.extension().is_none_or(|s| s != "rc") {
                continue;
            }
            let bytes = read_file(&path, Limits::expanded().resource_bytes)?;
            let parts: Vec<_> = bytes.splitn(9, |&c| c == b'\n').collect();
            if parts.len() != 9 || parts[0] != b"METIS-RC1" || parts[3] != b"text/css" {
                continue;
            }
            let raw = std::str::from_utf8(parts[2])?;
            let root = base.join(raw)?;
            ensure!(public(&root), "Refusing a non-public stylesheet");
            let css = std::str::from_utf8(parts[8])?;
            let merged = capture.expand(&root, css.to_owned())?;
            if merged != css {
                let index = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .context("Invalid cache filename")?
                    .parse()?;
                put(&cache, index, base, raw, "text/css", &merged)?;
            }
        }
    }
    Ok(())
}

pub(super) fn run(operation: &str, address: &str, site: &Path) -> Result<()> {
    let base = Url::parse(address)?;
    ensure!(public(&base), "Capture requires a public HTTPS URL");
    let mut capture = Capture::new()?;
    if operation == "reinline" {
        return reinline(&mut capture, &base, site);
    }
    let scripts = operation == "fetch-js";
    ensure!(scripts || operation == "fetch", "Unknown capture request");
    let mut job = Job::new(Operation::Discover, base.as_str());
    let page = site.join("page.html");
    let cache = site.join(if scripts { "cache_js" } else { "cache" });
    let staging = site.join(if scripts { "cache_js.tmp" } else { "cache.tmp" });
    ensure!(
        !cache.exists() && (scripts || !page.exists()),
        "Capture already exists"
    );
    job.document.html = if scripts {
        let bytes = read_file(&page, MODE.page_bytes_ceiling())?;
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        let html = capture
            .get(&base, "", MODE.page_bytes_ceiling())
            .context("Document unavailable")?;
        ensure!(html.len() >= 500, "Document too short for the corpus");
        html
    };
    let discovered = dispatch(&job)?;
    fs::create_dir_all(site)?;
    fs::create_dir(&staging)?;
    let _cleanup = Staging(staging.clone());
    if scripts {
        load_cache(&site.join("cache"), &mut job.document)?;
        capture.remaining = capture
            .remaining
            .saturating_sub(job.document.resource_size());
        for (i, (raw, body)) in job.document.resources.iter().enumerate() {
            put(&staging, i, &base, raw, "text/css", body)?;
        }
    }
    let mut targets = if scripts {
        discovered.scripts
    } else {
        discovered.styles
    };
    let mut seen: HashSet<String> = job.document.resources.keys().cloned().collect();
    for round in 0..=3 {
        let before = job.document.resources.len();
        for target in targets {
            if !seen.insert(target.clone()) {
                continue;
            }
            let Some(mut body) =
                capture.get(&base, &target, metis_engine::protocol::SCRIPT_LOAD_LIMIT)
            else {
                continue;
            };
            let mime = if scripts {
                if round == 0 {
                    "text/javascript"
                } else {
                    "application/octet-stream"
                }
            } else {
                body = capture.expand(&base.join(&target)?, body)?;
                "text/css"
            };
            if job.document.resource_size() + body.len() > job.document.limits.resource_bytes {
                break;
            }
            put(
                &staging,
                job.document.resources.len(),
                &base,
                &target,
                mime,
                &body,
            )?;
            job.document.resources.insert(target, body);
        }
        if !scripts || round == 3 || (round > 0 && before == job.document.resources.len()) {
            break;
        }
        job.operation = Operation::Run {
            ticks: 40,
            empty_ok: false,
        };
        targets = dispatch(&job)?.requests;
    }
    if !scripts {
        fs::write(site.join("url.txt"), base.as_str())?;
        fs::write(page, job.document.html)?;
    }
    fs::rename(staging, cache)?;
    println!(
        "Saved {} responses for {base}",
        job.document.resources.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captures_only_public_https_without_credentials() {
        for address in [
            "https://127.0.0.1",
            "https://localhost",
            "https://[::1]",
            "http://example.com",
            "https://user@example.com",
            "file:///dev/null",
        ] {
            assert!(!public(&Url::parse(address).unwrap()));
        }
        assert!(public(&Url::parse("https://example.com").unwrap()));
    }
}
