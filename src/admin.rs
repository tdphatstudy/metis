//! What the machine's administrator forbids, and the sites the reader gave the larger budget.
//!
//! `/etc/metis/policy.toml` applies to every profile. `METIS_POLICY` may name one more file.
//! A second file can only add restrictions, so the variable is no way around the first. A
//! policy that cannot be read stops Metis: an ignored policy would look like an obeyed one.
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::sync::{OnceLock, RwLock};

const SYSTEM_POLICY: &str = "/etc/metis/policy.toml";
const MAX_BYTES: usize = 65_536;

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct File {
    /// When not empty, only these hosts and their subdomains may be requested.
    allowed_hosts: Vec<String>,
    blocked_hosts: Vec<String>,
    javascript: Option<bool>,
    downloads: Option<bool>,
    search_suggestions: Option<bool>,
    external_player: Option<bool>,
}

/// The restrictions of every policy file together.
#[derive(Debug, Default)]
pub struct Policy {
    /// One list per file that has one; a host has to be on all of them.
    allowed: Vec<Vec<String>>,
    blocked: Vec<String>,
    pub no_javascript: bool,
    pub no_downloads: bool,
    pub no_suggestions: bool,
    pub no_player: bool,
}

fn hosts(list: Vec<String>) -> Result<Vec<String>> {
    list.into_iter()
        .map(|entry| {
            let name = entry
                .trim()
                .trim_start_matches("*.")
                .trim_matches('.')
                .to_ascii_lowercase();
            // The same normalization addresses get, so that international names match.
            match url::Host::parse(&name) {
                Ok(host) if !name.is_empty() => Ok(host.to_string()),
                _ => bail!("Not a host name: {entry:?}"),
            }
        })
        .collect()
}

fn on(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

impl Policy {
    fn add(&mut self, text: &str) -> Result<()> {
        let file: File = toml::from_str(text)?;
        if !file.allowed_hosts.is_empty() {
            self.allowed.push(hosts(file.allowed_hosts)?);
        }
        self.blocked.extend(hosts(file.blocked_hosts)?);
        self.no_javascript |= file.javascript == Some(false);
        self.no_downloads |= file.downloads == Some(false);
        self.no_suggestions |= file.search_suggestions == Some(false);
        self.no_player |= file.external_player == Some(false);
        Ok(())
    }
    /// Refuse an address the policy does not admit.
    pub fn check(&self, url: &url::Url) -> Result<()> {
        let host = url.host_str().unwrap_or_default().trim_end_matches('.');
        if self.blocked.iter().any(|domain| on(host, domain))
            || !self
                .allowed
                .iter()
                .all(|list| list.iter().any(|domain| on(host, domain)))
        {
            bail!("Blocked by administrator policy: {host}");
        }
        Ok(())
    }
}

fn read(path: &std::path::Path, policy: &mut Policy, required: bool) -> Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if !required && error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error).with_context(|| format!("{}", path.display())),
    };
    if text.len() > MAX_BYTES {
        bail!("Policy file too large: {}", path.display());
    }
    policy
        .add(&text)
        .with_context(|| format!("Invalid policy {}", path.display()))
}

static POLICY: OnceLock<Policy> = OnceLock::new();

/// Read the policy files. Called once, before anything can reach the network.
pub fn load() -> Result<()> {
    let mut policy = Policy::default();
    read(SYSTEM_POLICY.as_ref(), &mut policy, false)?;
    if let Some(path) = std::env::var_os("METIS_POLICY") {
        read(path.as_ref(), &mut policy, true)?;
    }
    let _ = POLICY.set(policy);
    Ok(())
}

pub fn policy() -> &'static Policy {
    POLICY.get_or_init(Policy::default)
}

static STRICT_STANDARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn lock_standard() {
    STRICT_STANDARD.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn strict_standard() -> bool {
    STRICT_STANDARD.load(std::sync::atomic::Ordering::Relaxed)
}

static EXPANDED_SITES: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// The hosts of this profile that are rendered with the Expanded budget.
pub fn set_expanded_sites(sites: &[String]) {
    if let Ok(mut current) = EXPANDED_SITES.write() {
        *current = sites.to_vec();
    }
}

/// Hosts whose pages outgrew the Standard budget in this session; `None` while that is off.
static RAISED_SITES: RwLock<Option<Vec<String>>> = RwLock::new(None);
/// An Expanded page may use this much more memory than a Standard one.
const RAISE_NEEDS_KB: u64 = 640 * 1024;

pub fn set_auto_expand(on: bool) {
    if let Ok(mut raised) = RAISED_SITES.write() {
        match (on, raised.is_some()) {
            (true, false) => *raised = Some(Vec::new()),
            (false, _) => *raised = None,
            _ => {}
        }
    }
}

fn available_memory_kb() -> Option<u64> {
    let host: u64 = std::fs::read_to_string("/proc/meminfo")
        .ok()?
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let membership = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    if let Some(group) = membership.lines().find_map(|line| line.strip_prefix("0::")) {
        let root = std::path::Path::new("/sys/fs/cgroup");
        let group = root.join(group.strip_prefix('/')?);
        // A container may mount its own cgroup at the root of the hierarchy.
        let group = if group.is_dir() {
            group.as_path()
        } else {
            root
        };
        cgroup_headroom(root, group, host)
    } else if membership.lines().any(|line| {
        line.split(':')
            .nth(1)
            .is_some_and(|controllers| controllers.split(',').any(|c| c == "memory"))
    }) {
        // Keep automatic expansion off when the effective v1 limit is unknown.
        None
    } else {
        Some(host)
    }
}

fn cgroup_headroom(root: &std::path::Path, group: &std::path::Path, host_kb: u64) -> Option<u64> {
    let mut available = host_kb;
    for directory in group.ancestors() {
        let limit = match std::fs::read_to_string(directory.join("memory.max")) {
            Ok(value) => value,
            // The unified hierarchy root can omit the memory controller files.
            Err(error) if directory == root && error.kind() == std::io::ErrorKind::NotFound => {
                break
            }
            Err(_) => return None,
        };
        if limit.trim() != "max" {
            let limit: u64 = limit.trim().parse().ok()?;
            let used: u64 = std::fs::read_to_string(directory.join("memory.current"))
                .ok()?
                .trim()
                .parse()
                .ok()?;
            available = available.min(limit.saturating_sub(used) / 1024);
        }
        if directory == root {
            break;
        }
    }
    Some(available)
}

fn allows_expansion(session: &crate::limits::Limits) -> bool {
    !strict_standard()
        && *session
            == crate::limits::Limits {
                max_tabs: session.max_tabs,
                ..Default::default()
            }
}

/// Let the site of `url` use the Expanded budget from now on, because its page did not fit.
/// False when it already does, when the reader chose other limits, or on a small machine.
pub fn raise(url: &url::Url, session: &crate::limits::Limits) -> bool {
    let (Some(host), Ok(mut raised)) = (url.host_str(), RAISED_SITES.write()) else {
        return false;
    };
    let Some(sites) = raised.as_mut() else {
        return false;
    };
    if !allows_expansion(session)
        || sites.len() >= 256
        || sites.iter().any(|site| site == host)
        || limits_listed(host)
        || available_memory_kb().is_none_or(|free| free < RAISE_NEEDS_KB)
    {
        return false;
    }
    sites.push(host.to_owned());
    true
}

fn limits_listed(host: &str) -> bool {
    EXPANDED_SITES
        .read()
        .is_ok_and(|sites| sites.iter().any(|site| site == host))
}

/// The budget for a document at `url`: the session's, or Expanded for a listed or raised site.
pub fn limits_for(url: &url::Url, session: &crate::limits::Limits) -> crate::limits::Limits {
    if !allows_expansion(session) {
        return session.clone();
    }
    let listed = url.host_str().is_some_and(|host| {
        limits_listed(host)
            || RAISED_SITES.read().is_ok_and(|raised| {
                raised
                    .as_ref()
                    .is_some_and(|sites| sites.iter().any(|site| site == host))
                    && available_memory_kb().is_some_and(|free| free >= RAISE_NEEDS_KB)
            })
    });
    if listed && session.mode == crate::limits::ResourceMode::Standard {
        let mut limits = crate::limits::Limits::for_mode(crate::limits::ResourceMode::Expanded);
        limits.max_tabs = session.max_tabs;
        limits
    } else {
        session.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_headroom_uses_the_lowest_ancestor_limit() {
        let temp = crate::scratch::Scratch::new("cgroup-test").unwrap();
        let parent = temp.path().join("parent");
        let child = parent.join("child");
        std::fs::create_dir_all(&child).unwrap();
        std::fs::write(child.join("memory.max"), "max").unwrap();
        std::fs::write(parent.join("memory.max"), "1048576").unwrap();
        std::fs::write(parent.join("memory.current"), "524288").unwrap();
        assert_eq!(cgroup_headroom(temp.path(), &child, 4096), Some(512));
        assert_eq!(cgroup_headroom(temp.path(), &child, 256), Some(256));
        std::fs::write(parent.join("memory.current"), "2097152").unwrap();
        assert_eq!(cgroup_headroom(temp.path(), &child, 4096), Some(0));
        std::fs::remove_file(parent.join("memory.current")).unwrap();
        assert_eq!(cgroup_headroom(temp.path(), &child, 4096), None);
    }

    fn url(value: &str) -> url::Url {
        url::Url::parse(value).unwrap()
    }

    #[test]
    fn hosts_are_matched_with_their_subdomains_and_nothing_else() {
        let mut policy = Policy::default();
        policy
            .add("blocked_hosts=['*.Ads.example', 'bücher.example']")
            .unwrap();
        for blocked in [
            "http://ads.example/",
            "https://a.ads.example./x",
            "https://xn--bcher-kva.example/",
        ] {
            assert!(policy.check(&url(blocked)).is_err(), "{blocked}");
        }
        assert!(policy.check(&url("http://notads.example/")).is_ok());
    }

    #[test]
    fn a_second_file_can_only_tighten() {
        let mut policy = Policy::default();
        policy
            .add("allowed_hosts=['corp.example']\njavascript=false")
            .unwrap();
        policy
            .add("allowed_hosts=['corp.example','evil.example']\njavascript=true")
            .unwrap();
        assert!(policy.check(&url("https://wiki.corp.example/")).is_ok());
        assert!(policy.check(&url("https://evil.example/")).is_err());
        assert!(policy.no_javascript);
    }

    #[test]
    fn a_mistyped_policy_is_an_error_and_not_an_empty_one() {
        for bad in [
            "blocked_host=['a.example']",
            "blocked_hosts=['a b']",
            "javascript='no'",
        ] {
            assert!(Policy::default().add(bad).is_err(), "{bad}");
        }
    }
}
