//! Semver checking operations trait

use miette::Result;

/// Result of semver checking
#[derive(Debug, Clone, Default)]
pub(crate) struct SemverCheckResult {
    /// Whether the crate has been released
    pub is_released: bool,
    /// Whether breaking changes were detected
    pub has_breaking_changes: bool,
    /// Output from cargo-semver-checks
    pub output: Option<String>,
}

/// Semver checking operations abstraction
///
/// This trait abstracts cargo-semver-checks calls, enabling testing without
/// the actual tool.
pub(crate) trait SemverOps {
    /// Check a released crate for semver violations against a baseline ref.
    ///
    /// The `base_ref` is the git ref to compare against (e.g., "origin/main").
    /// [`crate::support::semver::check_crate`] decides whether the crate is released first.
    fn check_crate(&self, crate_name: &str, base_ref: &str) -> Result<SemverCheckResult>;
}
