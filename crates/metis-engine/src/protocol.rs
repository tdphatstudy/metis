use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub const MAX_REQUEST: usize = 8_000_000;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavigationKind {
    Assign,
    Replace,
    Reload,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationRequest {
    pub kind: NavigationKind,
    pub target: String,
    pub base: Option<String>,
}
impl NavigationRequest {
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.target.len() > 8192
            || self
                .base
                .as_ref()
                .is_some_and(|s| s.len() > 8192 || s.chars().any(char::is_control))
            || self.target.chars().any(char::is_control)
            || (self.kind == NavigationKind::Reload
                && (!self.target.is_empty() || self.base.is_some()))
        {
            anyhow::bail!("Invalid navigation request");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocationParts {
    pub href: String,
    pub origin: String,
    pub protocol: String,
    pub host: String,
    pub hostname: String,
    pub port: String,
    pub pathname: String,
    pub search: String,
    pub hash: String,
}
impl LocationParts {
    pub fn new(address: &str) -> anyhow::Result<Self> {
        let u = url::Url::parse(address)?;
        if address.len() > 8192
            || u.as_str().len() > 8192
            || address.chars().any(char::is_control)
            || !matches!(u.scheme(), "http" | "https")
            || u.host_str().is_none()
            || !u.username().is_empty()
            || u.password().is_some()
        {
            anyhow::bail!("Invalid committed document URL");
        }
        let hostname = u.host().map(|h| h.to_string()).unwrap_or_default();
        let port = u.port().map(|p| p.to_string()).unwrap_or_default();
        Ok(Self {
            href: u.to_string(),
            origin: u.origin().ascii_serialization(),
            protocol: format!("{}:", u.scheme()),
            host: if port.is_empty() {
                hostname.clone()
            } else {
                format!("{hostname}:{port}")
            },
            hostname,
            port,
            pathname: u.path().into(),
            search: u
                .query()
                .filter(|s| !s.is_empty())
                .map(|s| format!("?{s}"))
                .unwrap_or_default(),
            hash: u
                .fragment()
                .filter(|s| !s.is_empty())
                .map(|s| format!("#{s}"))
                .unwrap_or_default(),
        })
    }
    pub fn validate(&self) -> anyhow::Result<()> {
        if serde_json::to_value(Self::new(&self.href)?)? != serde_json::to_value(self)? {
            anyhow::bail!("Inconsistent committed URL parts");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavigationCommit {
    pub kind: NavigationKind,
    pub url: String,
    pub same_document: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenderRequest {
    pub version: u32,
    pub html: String,
    pub width: usize,
    pub javascript: bool,
    pub resources: BTreeMap<String, String>,
    pub base_url: String,
    pub csp: Vec<String>,
    #[serde(default)]
    pub limits: crate::limits::Limits,
}
impl RenderRequest {
    pub fn validate(&self) -> anyhow::Result<()> {
        self.limits.validate()?;
        if self.csp.len() > 32
            || self
                .csp
                .iter()
                .any(|s| s.len() > 8192 || s.chars().any(char::is_control))
            || self.base_url.len() > 8192
            || url::Url::parse(&self.base_url).map_or(true, |url| {
                !matches!(url.scheme(), "http" | "https") || url.host_str().is_none()
            })
            || self.base_url.chars().any(char::is_control)
            || LocationParts::new(&self.base_url).is_err()
        {
            anyhow::bail!("Invalid renderer document policy");
        }
        if self.version != 1
            || self.html.len() > self.limits.page_bytes
            || self.resources.len() > self.limits.resource_count
            || self
                .resources
                .iter()
                .any(|(key, value)| key.len() > 8192 || value.len() > self.limits.resource_bytes)
            || self.resources.values().map(String::len).sum::<usize>() > self.limits.resource_bytes
        {
            anyhow::bail!("Renderer request exceeds protocol limits");
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    CommitLocation {
        parts: Box<LocationParts>,
        width: usize,
    },
    Image {
        request: crate::media::ImageRequest,
    },
    Render {
        request: RenderRequest,
    },
    Event {
        target: usize,
        kind: String,
        value: Option<String>,
        width: usize,
    },
    Fields {
        fields: Vec<FieldUpdate>,
        submit: Option<usize>,
        width: usize,
    },
    Tick {
        width: usize,
    },
    Resize {
        width: usize,
    },
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldUpdate {
    pub target: usize,
    pub value: String,
    pub checked: Option<bool>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub id: u64,
    pub payload: Command,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub id: u64,
    #[serde(default)]
    pub navigation: Option<NavigationRequest>,
    #[serde(default)]
    pub commits: Vec<NavigationCommit>,
    pub page: Option<crate::engine::Page>,
    #[serde(default)]
    pub frame: Option<crate::media::Frame>,
    pub prevented: bool,
    pub error: Option<String>,
}
/// Every frame is bounded before JSON parsing, including a missing delimiter.
pub fn frame(reader: &mut impl std::io::BufRead, max: usize) -> anyhow::Result<Option<Vec<u8>>> {
    use std::io::{BufRead, Read};
    let mut data = Vec::new();
    (&mut *reader)
        .take((max + 1) as u64)
        .read_until(b'\n', &mut data)?;
    if data.is_empty() {
        return Ok(None);
    }
    if data.len() > max || data.last() != Some(&b'\n') {
        anyhow::bail!("Invalid or oversized IPC frame");
    }
    data.pop();
    Ok(Some(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn location_metadata_is_canonical_consistent_and_byte_bounded() {
        let mut parts = LocationParts::new("https://example.com:443/path?x=1#part").unwrap();
        assert_eq!(parts.href, "https://example.com/path?x=1#part");
        assert_eq!(parts.host, "example.com");
        parts.validate().unwrap();
        parts.origin = "https://forged.invalid".into();
        assert!(parts.validate().is_err());
        assert!(LocationParts::new(&format!("https://example.com/{}", "界".repeat(1000))).is_err());
        assert!(LocationParts::new("https://user:password@example.com/").is_err());
        let ipv6 = LocationParts::new("http://[::1]:8080/path").unwrap();
        assert_eq!(ipv6.host, "[::1]:8080");
        ipv6.validate().unwrap();
    }
    #[test]
    fn a_large_script_fits_the_total_budget_and_tightened_limits_are_enforced() {
        let mut request = RenderRequest {
            version: 1,
            html: "<p>page</p>".into(),
            width: 80,
            javascript: true,
            resources: BTreeMap::from([("/large.js".into(), "x".repeat(1_210_000))]),
            base_url: "https://example.com/".into(),
            csp: vec![],
            limits: Default::default(),
        };
        request.validate().unwrap();
        request
            .resources
            .insert("/second.js".into(), "x".repeat(800_000));
        assert!(request.validate().is_err());
        request.resources.remove("/second.js");
        request.limits.resource_bytes = 1_000_000;
        assert!(request.validate().is_err());
        request.resources.clear();
        request.limits.resource_count = 0;
        request.resources.insert("/tiny.js".into(), "x".into());
        assert!(request.validate().is_err());
        request.resources.clear();
        request.limits.page_bytes = 16_384;
        request.html = "x".repeat(16_385);
        assert!(request.validate().is_err());
    }
    #[test]
    fn committed_location_parts_are_canonical_and_reject_forged_metadata() {
        for address in [
            "https://example.com:8443/a?b=1#start",
            "http://[::1]:8080/#",
            "https://example.com/?#",
        ] {
            let mut parts = LocationParts::new(address).unwrap();
            parts.validate().unwrap();
            parts.hostname = "forged.invalid".into();
            assert!(parts.validate().is_err());
        }
        for address in [
            "https://user:secret@example.com/",
            "file:///etc/passwd",
            "https://example.com/\n",
        ] {
            assert!(LocationParts::new(address).is_err());
        }
    }
    #[test]
    fn rejects_wrong_version_and_oversized_resources() {
        let mut request = RenderRequest {
            version: 2,
            html: String::new(),
            width: 80,
            javascript: false,
            resources: Default::default(),
            limits: Default::default(),
            base_url: "https://metis.invalid/".into(),
            csp: Vec::new(),
        };
        assert!(request.validate().is_err());
        request.version = 1;
        for base in [
            "example.com",
            "file:///etc/passwd",
            "https://example.com/\n",
        ] {
            request.base_url = base.into();
            assert!(request.validate().is_err(), "accepted {base:?}");
        }
        request.base_url = "https://metis.invalid/".into();
        assert!(request.validate().is_ok());
        request.resources.insert("/a".into(), "x".repeat(2_000_001));
        assert!(request.validate().is_err());
    }
}
