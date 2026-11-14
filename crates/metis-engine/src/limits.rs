use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
/// Configurable budgets may tighten the hard v0.1 protocol/sandbox ceilings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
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
    pub fn validate(&self) -> Result<()> {
        if !(1..=5).contains(&self.max_tabs)
            || !(16_384..=2_000_000).contains(&self.page_bytes)
            || !(65_536..=2_000_000).contains(&self.resource_bytes)
            || self.resource_count > 32
            || !(4..=32).contains(&self.javascript_memory_mb)
            || !(10..=500).contains(&self.javascript_timeout_ms)
            || !(64..=192).contains(&self.worker_memory_mb)
            || self.javascript_memory_mb * 2 > self.worker_memory_mb
            || !(500..=6000).contains(&self.worker_timeout_ms)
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
