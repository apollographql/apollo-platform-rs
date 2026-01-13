//! Semver checking operations trait

use miette::Result;

/// Result of semver checking
#[derive(Debug, Clone, Default)]
pub(crate) struct SemverCheckResult {
    /// Whether the crate has been released
    pub is_released: bool,
    /// Latest release tag (if released)
    pub latest_tag: Option<String>,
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
    /// Check a crate for semver violations against its latest release
    fn check_crate(&self, crate_name: &str) -> Result<SemverCheckResult>;
}
