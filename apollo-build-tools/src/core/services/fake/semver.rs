//! Fake semver operations for testing

use crate::core::services::{SemverCheckResult, SemverOps};
use miette::Result;
use std::cell::RefCell;
use std::collections::HashMap;

/// In-memory semver operations for testing
#[derive(Default)]
pub struct FakeSemverOps {
    /// Pre-configured results by crate name
    results: RefCell<HashMap<String, SemverCheckResult>>,
    /// Default result for crates not in the map
    default_result: RefCell<SemverCheckResult>,
}

impl FakeSemverOps {
    pub fn new() -> Self {
        Self {
            default_result: RefCell::new(SemverCheckResult {
                is_released: false,
                latest_tag: None,
                has_breaking_changes: false,
                output: None,
            }),
            ..Default::default()
        }
    }

    /// Set the result for a specific crate
    pub fn with_result(self, crate_name: impl Into<String>, result: SemverCheckResult) -> Self {
        self.results
            .borrow_mut()
            .insert(crate_name.into(), result);
        self
    }

    /// Set the default result for crates not explicitly configured
    pub fn with_default(self, result: SemverCheckResult) -> Self {
        *self.default_result.borrow_mut() = result;
        self
    }

    /// Configure a crate as unreleased (no tags)
    pub fn with_unreleased(self, crate_name: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: false,
                latest_tag: None,
                has_breaking_changes: false,
                output: None,
            },
        )
    }

    /// Configure a crate as released with no breaking changes
    pub fn with_released(self, crate_name: impl Into<String>, tag: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: true,
                latest_tag: Some(tag.into()),
                has_breaking_changes: false,
                output: Some("No breaking changes detected".to_string()),
            },
        )
    }

    /// Configure a crate as having breaking changes
    pub fn with_breaking(self, crate_name: impl Into<String>, tag: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: true,
                latest_tag: Some(tag.into()),
                has_breaking_changes: true,
                output: Some("Breaking changes detected:\n- removed function foo".to_string()),
            },
        )
    }
}

impl SemverOps for FakeSemverOps {
    fn check_crate(&self, crate_name: &str) -> Result<SemverCheckResult> {
        let results = self.results.borrow();
        Ok(results
            .get(crate_name)
            .cloned()
            .unwrap_or_else(|| self.default_result.borrow().clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unreleased_crate() {
        let semver = FakeSemverOps::new().with_unreleased("my-crate");

        let result = semver.check_crate("my-crate").unwrap();
        assert!(!result.is_released);
        assert!(result.latest_tag.is_none());
    }

    #[test]
    fn test_released_crate() {
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");

        let result = semver.check_crate("my-crate").unwrap();
        assert!(result.is_released);
        assert_eq!(result.latest_tag, Some("my-crate@1.0.0".to_string()));
        assert!(!result.has_breaking_changes);
    }

    #[test]
    fn test_breaking_changes() {
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");

        let result = semver.check_crate("my-crate").unwrap();
        assert!(result.is_released);
        assert!(result.has_breaking_changes);
    }

    #[test]
    fn test_default_result() {
        let semver = FakeSemverOps::new();

        let result = semver.check_crate("unknown-crate").unwrap();
        assert!(!result.is_released);
    }
}
