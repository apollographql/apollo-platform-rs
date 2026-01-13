//! Dependency state representation

use semver::Version;
use serde::{Deserialize, Serialize};

/// Represents the state of an internal workspace dependency
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum DependencyState {
    /// Pinned to a specific git tag.
    ///
    /// Example in Cargo.toml:
    /// ```toml
    /// apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core@0.1.0" }
    /// ```
    Pinned {
        /// The git tag this dependency is pinned to (e.g., "apollo-errors-core@0.1.0")
        tag: String,
    },

    /// Unpinned, using local path. This indicates the crate needs unreleased changes
    /// and must be released together with its dependency.
    ///
    /// Example in Cargo.toml:
    /// ```toml
    /// apollo-errors-core = { path = "../apollo-errors-core" }
    /// ```
    Unpinned,
}

impl DependencyState {
    /// Returns true if this dependency is unpinned (using path)
    pub(crate) fn is_unpinned(&self) -> bool {
        matches!(self, DependencyState::Unpinned)
    }
}

/// An external git dependency that may need to be published to a registry
///
/// These are dependencies on external repositories (not workspace members)
/// that use git references. When publishing to a cargo registry, git
/// dependencies are not allowed, so these must be published first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ExternalGitDep {
    /// Crate name
    pub name: String,
    /// Git repository URL
    pub git_url: String,
    /// Git commit hash (full or short)
    pub commit: String,
    /// Base version to use for publishing (e.g., 0.0.7)
    pub base_version: Version,
    /// List of crates to publish from this repository (in order)
    pub crates: Vec<String>,
}

impl ExternalGitDep {
    /// Get the short commit hash (8 characters)
    pub(crate) fn short_commit(&self) -> &str {
        &self.commit[..8.min(self.commit.len())]
    }

    /// Get the version string that would be used when publishing
    ///
    /// Format: `<base-version>-apollo.<short-commit>`
    /// Example: `0.0.7-apollo.001b7092`
    pub(crate) fn publish_version(&self) -> String {
        format!("{}-apollo.{}", self.base_version, self.short_commit())
    }
}

#[cfg(test)]
impl DependencyState {
    /// Returns true if this dependency is pinned to a specific version (test helper)
    pub fn is_pinned(&self) -> bool {
        matches!(self, DependencyState::Pinned { .. })
    }

    /// Returns the tag if pinned, None otherwise (test helper)
    pub fn tag(&self) -> Option<&str> {
        match self {
            DependencyState::Pinned { tag } => Some(tag),
            DependencyState::Unpinned => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pinned_state() {
        let state = DependencyState::Pinned {
            tag: "apollo-errors-core@0.1.0".to_string(),
        };
        assert!(state.is_pinned());
        assert!(!state.is_unpinned());
        assert_eq!(state.tag(), Some("apollo-errors-core@0.1.0"));
    }

    #[test]
    fn test_unpinned_state() {
        let state = DependencyState::Unpinned;
        assert!(!state.is_pinned());
        assert!(state.is_unpinned());
        assert_eq!(state.tag(), None);
    }
}
