//! Semver checking using cargo-semver-checks

use crate::services::Context;
use crate::support::release_settings::ReleaseSettings;
use miette::Result;

// Re-export the result type from services
pub(crate) use crate::services::SemverCheckResult as SemverResult;

/// Check a crate for semver violations against a baseline ref. A crate with no release tag
/// is unreleased and isn't checked.
pub(crate) fn check_crate(ctx: &Context, crate_name: &str, base_ref: &str) -> Result<SemverResult> {
    if !is_released(ctx, crate_name)? {
        println!("No release tags found for {crate_name} - skipping semver check");
        return Ok(SemverResult::default());
    }
    ctx.semver.check_crate(crate_name, base_ref)
}

/// Whether `crate_name` has a tag named by `tags.template`, read back the same way the
/// workspace loader reads it.
fn is_released(ctx: &Context, crate_name: &str) -> Result<bool> {
    let tags = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?.tags;
    let crates: Vec<String> = ctx
        .metadata
        .all_crates()?
        .into_iter()
        .map(|meta| meta.name)
        .collect();
    Ok(ctx
        .git
        .tags(&tags.glob(crate_name))?
        .iter()
        .any(|tag| tags.version(crate_name, tag, &crates).is_some()))
}

/// Detect changed crates from diff using metadata
pub(crate) fn detect_changed_crates(ctx: &Context, base_ref: &str) -> Result<Vec<String>> {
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
    use crate::services::{Context, CrateMeta, FakeGitOps, FakeMetadataOps, FakeSemverOps};

    fn tagged_context(tags: &[&str], config: Option<&str>, semver: FakeSemverOps) -> Context {
        let fs = match config {
            Some(text) => crate::services::FakeFileOps::with_files([(
                "/test/workspace/.build-tools/config.toml",
                text,
            )]),
            None => crate::services::FakeFileOps::new(),
        };
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("crate", "crate"))
            .with_crate(CrateMeta::library("my-crate", "my-crate"));
        Context::test_with_all_fakes(
            FakeGitOps::new().with_tags(tags.iter().copied()),
            crate::services::FakeCargoOps::new(),
            crate::services::FakeGithubOps::new(),
            fs,
            metadata,
            semver,
        )
    }

    const VERSION_FIRST: &str = "version = 1\n[tags]\ntemplate = \"v{version}-{crate}\"\n";

    #[test]
    fn test_check_crate_without_a_release_tag_is_unreleased_and_unchecked() {
        let semver = FakeSemverOps::new().with_breaking("my-crate");
        let recorder = semver.recorder();
        let ctx = tagged_context(&["other@1.0.0"], None, semver);

        let result = check_crate(&ctx, "my-crate", "origin/main").unwrap();
        assert!(!result.is_released);
        assert!(!result.has_breaking_changes);
        assert!(recorder.calls().is_empty());
    }

    #[test]
    fn test_check_crate_released_no_breaking() {
        let semver = FakeSemverOps::new().with_released("my-crate");
        let ctx = tagged_context(&["my-crate@1.0.0"], None, semver);

        let result = check_crate(&ctx, "my-crate", "origin/main").unwrap();
        assert!(result.is_released);
        assert!(!result.has_breaking_changes);
    }

    #[test]
    fn test_check_crate_with_breaking_changes() {
        let semver = FakeSemverOps::new().with_breaking("my-crate");
        let ctx = tagged_context(&["my-crate@1.0.0"], None, semver);

        let result = check_crate(&ctx, "my-crate", "origin/main").unwrap();
        assert!(result.is_released);
        assert!(result.has_breaking_changes);
    }

    #[test]
    fn test_check_crate_finds_release_tags_named_by_the_template() {
        let semver = FakeSemverOps::new().with_breaking("my-crate");
        let recorder = semver.recorder();
        let ctx = tagged_context(&["v1.0.0-my-crate"], Some(VERSION_FIRST), semver);

        let result = check_crate(&ctx, "my-crate", "origin/main").unwrap();
        assert!(result.is_released);
        assert!(result.has_breaking_changes);
        assert_eq!(recorder.calls().len(), 1);
    }

    #[test]
    fn test_check_crate_ignores_another_crates_tags_and_the_default_names() {
        // `v1.0.0-my-crate` fits `crate`'s glob, but it's `my-crate`'s tag.
        let semver = FakeSemverOps::new().with_breaking("crate");
        let recorder = semver.recorder();
        let ctx = tagged_context(
            &["v1.0.0-my-crate", "crate@1.0.0"],
            Some(VERSION_FIRST),
            semver,
        );

        let result = check_crate(&ctx, "crate", "origin/main").unwrap();
        assert!(!result.is_released);
        assert!(recorder.calls().is_empty());
    }

    #[test]
    fn test_detect_changed_crates_single_crate() {
        let git = FakeGitOps::new().with_changed_files(["foo/src/lib.rs", "foo/Cargo.toml"]);
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "foo"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::services::FakeCargoOps::new(),
            crate::services::FakeGithubOps::new(),
            crate::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        assert_eq!(changed, vec!["foo"]);
    }

    #[test]
    fn test_detect_changed_crates_multiple_crates() {
        let git = FakeGitOps::new().with_changed_files([
            "foo/src/lib.rs",
            "bar/src/main.rs",
            "bar/tests/test.rs",
        ]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("foo", "foo"))
            .with_crate(CrateMeta::library("bar", "bar"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::services::FakeCargoOps::new(),
            crate::services::FakeGithubOps::new(),
            crate::services::FakeFileOps::new(),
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
            crate::services::FakeCargoOps::new(),
            crate::services::FakeGithubOps::new(),
            crate::services::FakeFileOps::new(),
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
        let metadata = FakeMetadataOps::new().with_crate(CrateMeta::library("foo", "crates/foo"));

        let ctx = Context::test_with_all_fakes(
            git,
            crate::services::FakeCargoOps::new(),
            crate::services::FakeGithubOps::new(),
            crate::services::FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );

        let changed = detect_changed_crates(&ctx, "origin/main").unwrap();
        assert_eq!(changed, vec!["foo"]);
    }
}
