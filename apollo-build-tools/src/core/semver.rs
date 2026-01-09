//! Semver checking using cargo-semver-checks

use crate::core::services::Context;
use miette::Result;

// Re-export the result type from services
pub use crate::core::services::SemverCheckResult as SemverResult;

/// Check a crate for semver violations
pub fn check_crate(ctx: &Context, crate_name: &str) -> Result<SemverResult> {
    ctx.semver.check_crate(crate_name)
}

/// Detect changed crates from diff using metadata
pub fn detect_changed_crates(ctx: &Context, base_ref: &str) -> Result<Vec<String>> {
    let changed_files = ctx.git.changed_files(base_ref)?;
    let crate_paths = ctx.metadata.crate_paths()?;

    let mut changed_crates = std::collections::HashSet::new();

    for file in &changed_files {
        // Find which crate this file belongs to
        for (crate_name, crate_path) in &crate_paths {
            let crate_path_str = crate_path.to_string_lossy();
            if file.starts_with(crate_path_str.as_ref()) {
                changed_crates.insert(crate_name.clone());
                break;
            }
        }
    }

    Ok(changed_crates.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::{
        CrateMeta, Context, FakeGitOps, FakeMetadataOps, FakeSemverOps,
    };

    #[test]
    fn test_check_crate_unreleased() {
        let semver = FakeSemverOps::new().with_unreleased("my-crate");
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            FakeMetadataOps::new(),
            semver,
        );

        let result = check_crate(&ctx, "my-crate").unwrap();
        assert!(!result.is_released);
        assert!(!result.has_breaking_changes);
    }

    #[test]
    fn test_check_crate_released_no_breaking() {
        let semver = FakeSemverOps::new().with_released("my-crate", "my-crate@1.0.0");
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            FakeMetadataOps::new(),
            semver,
        );

        let result = check_crate(&ctx, "my-crate").unwrap();
        assert!(result.is_released);
        assert!(!result.has_breaking_changes);
        assert_eq!(result.latest_tag, Some("my-crate@1.0.0".to_string()));
    }

    #[test]
    fn test_check_crate_with_breaking_changes() {
        let semver = FakeSemverOps::new().with_breaking("my-crate", "my-crate@1.0.0");
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            FakeMetadataOps::new(),
            semver,
        );

        let result = check_crate(&ctx, "my-crate").unwrap();
        assert!(result.is_released);
        assert!(result.has_breaking_changes);
    }

    #[test]
    fn test_detect_changed_crates_single_crate() {
        let git = FakeGitOps::new().with_changed_files(["foo/src/lib.rs", "foo/Cargo.toml"]);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "foo"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        assert_eq!(changed, vec!["foo"]);
    }

    #[test]
    fn test_detect_changed_crates_multiple_crates() {
        let git = FakeGitOps::new()
            .with_changed_files(["foo/src/lib.rs", "bar/src/main.rs", "bar/tests/test.rs"]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let mut changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        changed.sort();
        assert_eq!(changed, vec!["bar", "foo"]);
    }

    #[test]
    fn test_detect_changed_crates_no_matches() {
        let git = FakeGitOps::new().with_changed_files(["README.md", ".github/workflows/ci.yml"]);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "foo"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        assert!(changed.is_empty());
    }

    #[test]
    fn test_detect_changed_crates_nested_paths() {
        // Files in crates/foo should match the foo crate
        let git = FakeGitOps::new().with_changed_files(["crates/foo/src/lib.rs"]);
        let metadata =
            FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "crates/foo"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::core::services::FakeCargoOps::new(),
            crate::core::services::FakeGithubOps::new(),
            crate::core::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        assert_eq!(changed, vec!["foo"]);
    }
}
