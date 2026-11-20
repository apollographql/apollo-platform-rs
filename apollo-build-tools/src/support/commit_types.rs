//! Commit type classification and bump level mapping
//!
//! Single source of truth for conventional commit type handling.

use serde::{Deserialize, Serialize};

/// Semver bump level derived from commit type
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum BumpLevel {
    None,
    Patch,
    Minor,
    Major,
}

impl BumpLevel {
    /// Determine bump level from commit type and breaking flag
    pub(crate) fn from_commit(commit_type: &str, breaking: bool) -> Self {
        if breaking {
            BumpLevel::Major
        } else {
            match commit_type {
                "feat" => BumpLevel::Minor,
                "fix" | "perf" | "refactor" | "docs" | "style" | "test" | "chore" | "build"
                | "ci" => BumpLevel::Patch,
                _ => BumpLevel::None,
            }
        }
    }
}

/// Changelog change type for grouping entries
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) enum ChangeType {
    Breaking,
    Feature,
    Fix,
    Performance,
    Documentation,
    Other,
}

impl ChangeType {
    /// Every change type, in changelog section order
    pub(crate) const ALL: [ChangeType; 6] = [
        ChangeType::Breaking,
        ChangeType::Feature,
        ChangeType::Fix,
        ChangeType::Performance,
        ChangeType::Documentation,
        ChangeType::Other,
    ];

    /// Convert from conventional commit type
    pub(crate) fn from_commit(commit_type: &str, breaking: bool) -> Self {
        if breaking {
            return ChangeType::Breaking;
        }
        match commit_type {
            "feat" => ChangeType::Feature,
            "fix" => ChangeType::Fix,
            "perf" => ChangeType::Performance,
            "docs" => ChangeType::Documentation,
            _ => ChangeType::Other,
        }
    }

    /// Section title for changelog output
    pub(crate) fn section_title(&self) -> &'static str {
        match self {
            ChangeType::Breaking => "💥 Breaking Changes",
            ChangeType::Feature => "✨ Features",
            ChangeType::Fix => "🐛 Bug Fixes",
            ChangeType::Performance => "⚡ Performance",
            ChangeType::Documentation => "📚 Documentation",
            ChangeType::Other => "🔧 Other Changes",
        }
    }

    /// Sort order for changelog sections
    pub(crate) fn order(&self) -> u8 {
        match self {
            ChangeType::Breaking => 0,
            ChangeType::Feature => 1,
            ChangeType::Fix => 2,
            ChangeType::Performance => 3,
            ChangeType::Documentation => 4,
            ChangeType::Other => 5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bump_level_breaking_always_major() {
        assert_eq!(BumpLevel::from_commit("feat", true), BumpLevel::Major);
        assert_eq!(BumpLevel::from_commit("fix", true), BumpLevel::Major);
        assert_eq!(BumpLevel::from_commit("chore", true), BumpLevel::Major);
    }

    #[test]
    fn test_bump_level_feat_is_minor() {
        assert_eq!(BumpLevel::from_commit("feat", false), BumpLevel::Minor);
    }

    #[test]
    fn test_bump_level_fix_types_are_patch() {
        for t in &[
            "fix", "perf", "refactor", "docs", "style", "test", "chore", "build", "ci",
        ] {
            assert_eq!(
                BumpLevel::from_commit(t, false),
                BumpLevel::Patch,
                "Expected {} to be Patch",
                t
            );
        }
    }

    #[test]
    fn test_bump_level_unknown_is_none() {
        assert_eq!(BumpLevel::from_commit("unknown", false), BumpLevel::None);
    }

    #[test]
    fn test_change_type_breaking_overrides() {
        assert_eq!(ChangeType::from_commit("feat", true), ChangeType::Breaking);
        assert_eq!(ChangeType::from_commit("fix", true), ChangeType::Breaking);
    }

    #[test]
    fn test_change_type_mapping() {
        assert_eq!(ChangeType::from_commit("feat", false), ChangeType::Feature);
        assert_eq!(ChangeType::from_commit("fix", false), ChangeType::Fix);
        assert_eq!(
            ChangeType::from_commit("perf", false),
            ChangeType::Performance
        );
        assert_eq!(
            ChangeType::from_commit("docs", false),
            ChangeType::Documentation
        );
        assert_eq!(ChangeType::from_commit("chore", false), ChangeType::Other);
    }

    #[test]
    fn test_change_type_ordering() {
        assert!(ChangeType::Breaking.order() < ChangeType::Feature.order());
        assert!(ChangeType::Feature.order() < ChangeType::Fix.order());
        assert!(ChangeType::Fix.order() < ChangeType::Performance.order());
        assert!(ChangeType::Performance.order() < ChangeType::Documentation.order());
        assert!(ChangeType::Documentation.order() < ChangeType::Other.order());
    }
}
