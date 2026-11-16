use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
/// Trusted, explicit capacity selection; standard preserves the v0.1 ceilings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceMode {
    #[default]
    Standard,
    Expanded,
}
impl ResourceMode {
    fn is_standard(&self) -> bool {
        *self == Self::Standard
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Expanded => "expanded",
        }
    }
    pub fn javascript_stack_bytes(self) -> usize {
        match self {
            Self::Standard => 256 * 1024,
            Self::Expanded => 1024 * 1024,
        }
    }
    pub fn worker_memory_ceiling(self) -> usize {
        match self {
            Self::Standard => 192,
            Self::Expanded => 384,
        }
    }
}
impl std::fmt::Display for ResourceMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
impl std::str::FromStr for ResourceMode {
    type Err = String;
    fn from_str(value: &str) -> std::result::Result<Self, Self::Err> {
        match value {
            "standard" => Ok(Self::Standard),
            "expanded" => Ok(Self::Expanded),
            _ => Err("Resource mode must be standard or expanded".into()),
        }
    }
}
/// Configurable budgets may tighten the ceilings of the selected capacity mode.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    #[serde(skip_serializing_if = "ResourceMode::is_standard")]
    pub mode: ResourceMode,
    pub max_tabs: usize,
    pub page_bytes: usize,
    pub resource_bytes: usize,
    pub resource_count: usize,
    pub javascript_memory_mb: usize,
    pub javascript_timeout_ms: u64,
    pub worker_memory_mb: usize,
    pub worker_timeout_ms: u64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            mode: ResourceMode::Standard,
            max_tabs: 5,
            page_bytes: 2_000_000,
            resource_bytes: 2_000_000,
            resource_count: 32,
            javascript_memory_mb: 24,
            javascript_timeout_ms: 500,
            worker_memory_mb: 192,
            worker_timeout_ms: 6000,
        }
    }
}
impl Limits {
    pub fn for_mode(mode: ResourceMode) -> Self {
        match mode {
            ResourceMode::Standard => Self::default(),
            ResourceMode::Expanded => Self::expanded(),
        }
    }
    pub fn expanded() -> Self {
        Self {
            mode: ResourceMode::Expanded,
            resource_bytes: 24_000_000,
            javascript_memory_mb: 96,
            javascript_timeout_ms: 2000,
            worker_memory_mb: 384,
            worker_timeout_ms: 10_000,
            ..Self::default()
        }
    }
    pub fn validate(&self) -> Result<()> {
        let ceiling = Self::for_mode(self.mode);
        if !(1..=5).contains(&self.max_tabs)
            || !(16_384..=2_000_000).contains(&self.page_bytes)
            || !(65_536..=ceiling.resource_bytes).contains(&self.resource_bytes)
            || self.resource_count > 32
            || !(4..=if self.mode == ResourceMode::Standard {
                32
            } else {
                96
            })
                .contains(&self.javascript_memory_mb)
            || !(10..=ceiling.javascript_timeout_ms).contains(&self.javascript_timeout_ms)
            || !(64..=self.mode.worker_memory_ceiling()).contains(&self.worker_memory_mb)
            || self.javascript_memory_mb * 2 > self.worker_memory_mb
            || !(500..=ceiling.worker_timeout_ms).contains(&self.worker_timeout_ms)
        {
            bail!("Resource limits are outside supported safe ranges");
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_is_opt_in_and_keeps_document_and_count_ceilings() {
        let standard = Limits::default();
        assert_eq!(standard.mode, ResourceMode::Standard);
        assert_eq!(standard.resource_bytes, 2_000_000);
        assert_eq!(standard.javascript_memory_mb, 24);
        assert_eq!(standard.worker_memory_mb, 192);
        let mut expanded = Limits::expanded();
        expanded.validate().unwrap();
        assert_eq!(expanded.page_bytes, standard.page_bytes);
        assert_eq!(expanded.resource_count, standard.resource_count);
        expanded.mode = ResourceMode::Standard;
        assert!(expanded.validate().is_err());
        for field in 0..7 {
            let mut too_large = Limits::expanded();
            match field {
                0 => too_large.resource_bytes += 1,
                1 => too_large.javascript_memory_mb += 1,
                2 => too_large.javascript_timeout_ms += 1,
                3 => too_large.worker_memory_mb += 1,
                4 => too_large.worker_timeout_ms += 1,
                5 => too_large.page_bytes += 1,
                _ => too_large.resource_count += 1,
            }
            assert!(too_large.validate().is_err(), "field {field}");
        }
    }
    #[test]
    fn old_serialized_limits_default_to_standard_and_unknown_modes_fail() {
        let old = serde_json::to_value(Limits::default()).unwrap();
        assert!(
            old.get("mode").is_none(),
            "standard settings retain the old serialization shape"
        );
        let mut object = old.as_object().unwrap().clone();
        object.remove("mode");
        let parsed: Limits = serde_json::from_value(object.into()).unwrap();
        assert_eq!(parsed.mode, ResourceMode::Standard);
        let encoded = serde_json::to_string(&Limits::expanded()).unwrap();
        let parsed: Limits = serde_json::from_str(&encoded).unwrap();
        assert_eq!(parsed.mode, ResourceMode::Expanded);
        assert_eq!(parsed.resource_bytes, 24_000_000);
        assert!(serde_json::from_str::<Limits>(r#"{"mode":"unlimited"}"#).is_err());
    }
    #[test]
    fn budgets_can_only_stay_within_hard_ceiling() {
        let mut limits = Limits::default();
        assert!(limits.validate().is_ok());
        limits.max_tabs = 6;
        assert!(limits.validate().is_err());
        limits.max_tabs = 3;
        limits.worker_timeout_ms = 20_000;
        assert!(limits.validate().is_err());
    }
}
