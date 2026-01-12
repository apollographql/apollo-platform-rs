//! Fake semver operations for testing

use crate::services::{SemverCheckResult, SemverOps};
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
