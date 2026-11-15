use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
pub const MAX_REQUEST: usize = 8_000_000;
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
