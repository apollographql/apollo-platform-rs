//! Fake semver operations for testing

use crate::services::{SemverCheckResult, SemverOps};
use miette::Result;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Record of a check_crate call
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemverCall {
    pub crate_name: String,
    pub base_ref: String,
}

/// Shared call recorder that can be cloned before passing FakeSemverOps to Context
#[derive(Clone, Default)]
pub struct SemverCallRecorder {
    calls: Arc<Mutex<Vec<SemverCall>>>,
}

impl SemverCallRecorder {
    /// Get all recorded calls
    pub fn calls(&self) -> Vec<SemverCall> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: SemverCall) {
        self.calls.lock().unwrap().push(call);
    }
}

/// In-memory semver operations for testing
///
/// Clone before passing to `Context` to retain access to the call recorder:
/// ```ignore
/// let semver = FakeSemverOps::new().with_released("my-crate");
/// let recorder = semver.recorder();
/// let ctx = Context::test_with_all_fakes(..., semver);
/// cmd.run(&ctx).unwrap();
/// assert!(!recorder.calls().is_empty());
/// ```
#[derive(Clone, Default)]
pub struct FakeSemverOps {
    /// Pre-configured results by crate name
    results: HashMap<String, SemverCheckResult>,
    /// Default result for crates not in the map
    default_result: SemverCheckResult,
    /// Shared call recorder
    recorder: SemverCallRecorder,
}

impl FakeSemverOps {
    pub fn new() -> Self {
        Self {
            default_result: SemverCheckResult {
                is_released: false,
                has_breaking_changes: false,
                output: None,
            },
            ..Default::default()
        }
    }

    /// Set the result for a specific crate
    pub fn with_result(mut self, crate_name: impl Into<String>, result: SemverCheckResult) -> Self {
        self.results.insert(crate_name.into(), result);
        self
    }

    /// Configure a crate as unreleased (no tags)
    pub fn with_unreleased(self, crate_name: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: false,
                has_breaking_changes: false,
                output: None,
            },
        )
    }

    /// Configure a crate as released with no breaking changes
    pub fn with_released(self, crate_name: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: true,
                has_breaking_changes: false,
                output: Some("No breaking changes detected".to_string()),
            },
        )
    }

    /// Configure a crate as having breaking changes
    pub fn with_breaking(self, crate_name: impl Into<String>) -> Self {
        self.with_result(
            crate_name,
            SemverCheckResult {
                is_released: true,
                has_breaking_changes: true,
                output: Some("Breaking changes detected:\n- removed function foo".to_string()),
            },
        )
    }

    /// Get a call recorder that can be used to inspect calls after the FakeSemverOps is moved
    pub fn recorder(&self) -> SemverCallRecorder {
        self.recorder.clone()
    }
}

impl SemverOps for FakeSemverOps {
    fn check_crate(&self, crate_name: &str, base_ref: &str) -> Result<SemverCheckResult> {
        self.recorder.record(SemverCall {
            crate_name: crate_name.to_string(),
            base_ref: base_ref.to_string(),
        });
        Ok(self
            .results
            .get(crate_name)
            .cloned()
            .unwrap_or_else(|| self.default_result.clone()))
    }
}
