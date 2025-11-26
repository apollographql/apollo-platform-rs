//! Dependency state representation

use serde::{Deserialize, Serialize};

/// Represents the state of an internal workspace dependency
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DependencyState {
    /// Pinned to a specific git tag.
    ///
    /// Example in Cargo.toml:
    /// ```toml
    /// apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.1.0" }
    /// ```
    Pinned {
        /// The git tag this dependency is pinned to (e.g., "apollo-errors-core-v0.1.0")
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
    pub fn is_unpinned(&self) -> bool {
        matches!(self, DependencyState::Unpinned)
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
            tag: "apollo-errors-core-v0.1.0".to_string(),
        };
        assert!(state.is_pinned());
        assert!(!state.is_unpinned());
        assert_eq!(state.tag(), Some("apollo-errors-core-v0.1.0"));
    }

    #[test]
    fn test_unpinned_state() {
        let state = DependencyState::Unpinned;
        assert!(!state.is_pinned());
        assert!(state.is_unpinned());
        assert_eq!(state.tag(), None);
    }
}
