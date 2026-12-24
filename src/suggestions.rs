//! Optional address-bar suggestions. This client has no profile cookies or page authority.
use anyhow::{bail, Context, Result};
use std::{
    io::Read,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

pub struct Job {
    pub generation: u64,
    pub endpoint: String,
    pub query: String,
}
pub struct Reply {
    pub generation: u64,
    pub phrases: Vec<String>,
}
pub struct Suggestions {
    sender: mpsc::SyncSender<Job>,
    replies: mpsc::Receiver<Reply>,
    generation: Arc<AtomicU64>,
}
impl Suggestions {
    pub fn new() -> Self {
        let (sender, jobs) = mpsc::sync_channel::<Job>(1);
        let (results, replies) = mpsc::sync_channel(1);
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        std::thread::spawn(move || {
            while let Ok(job) = jobs.recv() {
                if current.load(Ordering::Relaxed) != job.generation {
                    continue;
                }
                let phrases = fetch(&job.endpoint, &job.query).unwrap_or_default();
                if current.load(Ordering::Relaxed) == job.generation {
                    let _ = results.try_send(Reply {
                        generation: job.generation,
                        phrases,
                    });
                }
            }
        });
        Self {
            sender,
            replies,
            generation,
        }
    }
    pub fn invalidate(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub fn request(&self, job: Job) -> bool {
        self.sender.try_send(job).is_ok()
    }
    pub fn poll(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }
}
impl Drop for Suggestions {
    fn drop(&mut self) {
        self.invalidate();
    }
}
pub fn query(input: &str) -> Option<String> {
    let input = input.trim();
    if !(2..=128).contains(&input.chars().count())
        || input.chars().any(char::is_control)
        || input.contains(['.', ':', '/', '@', '\\'])
    {
        return None;
    }
    Some(input.into())
}
pub fn endpoint(template: &str) -> Result<url::Url> {
    if template.len() > 2048 || template.matches("{query}").count() != 1 {
        bail!("Suggestion URL must contain exactly one {{query}} placeholder");
    }
    let url = url::Url::parse(&template.replace("{query}", "test"))?;
    crate::network::http_url(&url)?;
    // Remote suggestions use TLS. Loopback HTTP allows local providers and tests.
    if url.scheme() != "https"
        && !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
    {
        bail!("Suggestion provider requires HTTPS (or loopback HTTP)");
    }
    if url.fragment().is_some()
        || url.query().is_none()
        || !template
            .split_once('?')
            .is_some_and(|(_, q)| q.contains("{query}"))
    {
        bail!("Suggestion placeholder must be in the query string");
    }
    Ok(url)
}
fn fetch(template: &str, query: &str) -> Result<Vec<String>> {
    let origin = endpoint(template)?.origin();
    let encoded: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    let url = url::Url::parse(&template.replace("{query}", &encoded))?;
    let policy = crate::admin::policy();
    if policy.no_suggestions {
        bail!("Search suggestions are turned off by administrator policy");
    }
    policy.check(&url)?;
    let client = crate::network::http_client()
        .timeout(Duration::from_millis(1500))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 3
                || crate::network::http_url(attempt.url()).is_err()
                || attempt.url().origin() != origin
            {
                attempt.error("Suggestion redirect blocked")
            } else {
                attempt.follow()
            }
        }))
        .build()?;
    let response = client
        .get(url)
        .header("Accept", "application/x-suggestions+json, application/json")
        .send()?
        .error_for_status()?;
    let mime = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim();
    if !matches!(mime, "application/json" | "application/x-suggestions+json") {
        bail!("Invalid suggestion MIME type");
    }
    if response.content_length().is_some_and(|n| n > 65536) {
        bail!("Suggestion response too large");
    }
    let mut bytes = Vec::new();
    response.take(65537).read_to_end(&mut bytes)?;
    if bytes.len() > 65536 {
        bail!("Suggestion response too large");
    }
    phrases(&bytes, query)
}
fn phrases(bytes: &[u8], query: &str) -> Result<Vec<String>> {
    let value: serde_json::Value = serde_json::from_slice(bytes)?;
    let array = value.as_array().context("Invalid suggestion list")?;
    if array.first().and_then(|v| v.as_str()) != Some(query) {
        bail!("Suggestion query mismatch");
    }
    let items = array
        .get(1)
        .and_then(|v| v.as_array())
        .context("Missing suggestions")?;
    let mut phrases = Vec::new();
    for item in items.iter().take(32) {
        let Some(s) = item.as_str() else {
            continue;
        };
        let s = s.trim();
        if s.chars().count() > 128
            || s.is_empty()
            || s.chars().any(char::is_control)
            || phrases.iter().any(|p| p == s)
        {
            continue;
        }
        phrases.push(s.to_owned());
        if phrases.len() == 6 {
            break;
        }
    }
    Ok(phrases)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn provider_urls_and_suggestion_payloads_are_bounded() {
        for url in [
            "http://example.com/?q={query}",
            "https://u:p@example.com/?q={query}",
            "https://example.com/{query}",
            "file:///x?q={query}",
        ] {
            assert!(endpoint(url).is_err());
        }
        assert!(endpoint("https://example.com/?q={query}").is_ok());
        let items = phrases(
            br#"["rust",["rust book","rust book",42,"bad\u001b]52", "rust language"]]"#,
            "rust",
        )
        .unwrap();
        assert_eq!(items, vec!["rust book", "rust language"]);
        assert!(phrases(br#"["different",["rust"]]"#, "rust").is_err());
        for text in ["x", "https://example.com", "me@example.com", "a\nsecret"] {
            assert!(query(text).is_none());
        }
        assert_eq!(query("Tiếng Việt"), Some("Tiếng Việt".into()));
    }
}
