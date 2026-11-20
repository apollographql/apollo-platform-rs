//! Tests for changelog rollup

use super::entry::{ChangelogEntry, PrMetadata};
use super::rollup::ChangelogRollup;
use crate::services::{
    Context, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
};
use crate::support::commit_types::ChangeType;
use chrono::Utc;
use indoc::indoc;
use std::path::PathBuf;

/// Create a test Context with the given github_repo
fn test_context_with_repo(github_repo: &str) -> Context {
    Context::test_with_all_fakes(
        FakeGitOps::new(),
        FakeCargoOps::new(),
        FakeGithubOps::new(),
        FakeFileOps::new(),
        FakeMetadataOps::new(),
        FakeSemverOps::new(),
    )
    .with_github_repo(github_repo)
}

/// Integration test for find_pr_via_gh - requires gh CLI and network access.
/// Run with: cargo test -p apollo-build-tools -- --ignored test_find_pr_via_gh
#[test]
#[ignore]
fn test_find_pr_via_gh() {
    use super::collector::ChangelogCollector;

    let ctx = Context::test();
    let collector = ChangelogCollector::with_context(&ctx);
    // Test against a known commit from this repo
    // Commit 2dcc5a50658b469d113a83d7357857516f5b660e is from PR #53
    let result = collector.find_pr_via_gh("2dcc5a50658b469d113a83d7357857516f5b660e");
    assert!(result.is_ok(), "find_pr_via_gh failed: {:?}", result.err());
    let (pr_number, pr_title, authors) = result.unwrap();
    assert_eq!(pr_number, 53);
    assert_eq!(pr_title, "chore(apollo-errors): simple");
    assert_eq!(authors, vec!["@BrynCooke"]);
}

#[test]
fn test_change_type_ordering() {
    assert!(ChangeType::Breaking.order() < ChangeType::Feature.order());
    assert!(ChangeType::Feature.order() < ChangeType::Fix.order());
    assert!(ChangeType::Fix.order() < ChangeType::Other.order());
}

#[test]
fn test_change_type_from_conventional() {
    assert_eq!(ChangeType::from_commit("feat", false), ChangeType::Feature);
    assert_eq!(ChangeType::from_commit("fix", false), ChangeType::Fix);
    assert_eq!(ChangeType::from_commit("feat", true), ChangeType::Breaking);
    assert_eq!(
        ChangeType::from_commit("anything", true),
        ChangeType::Breaking
    );
}

fn make_entry(
    description: &str,
    body: &str,
    change_type: ChangeType,
    breaking: bool,
    pr: Option<PrMetadata>,
) -> ChangelogEntry {
    ChangelogEntry {
        file_path: PathBuf::from("test.md"),
        description: description.to_string(),
        body: body.to_string(),
        breaking,
        change_type,
        pr,
        added_at: Utc::now(),
        related_prs: vec![],
    }
}

fn make_pr(number: u32) -> PrMetadata {
    PrMetadata {
        number: Some(number),
        title: format!("PR #{}", number),
        authors: vec!["@author".to_string()],
        commit_hash: "abc1234".to_string(),
        is_cherry_pick: false,
        cherry_picked_from: None,
    }
}

fn make_commit_only_metadata() -> PrMetadata {
    PrMetadata {
        number: None,
        title: "commit subject".to_string(),
        authors: vec!["@author".to_string()],
        commit_hash: "abc1234def5678".to_string(),
        is_cherry_pick: false,
        cherry_picked_from: None,
    }
}

#[test]
fn test_format_entry_simple() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry("add new feature", "", ChangeType::Feature, false, None);
    insta::assert_snapshot!(rollup.format_entry(&entry), @r"
#### add new feature
");
}

#[test]
fn test_format_entry_with_pr() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry(
        "add new feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(123)),
    );
    insta::assert_snapshot!(rollup.format_entry(&entry), @"#### add new feature ([#123](https://github.com/test-org/test-repo/pull/123)) by @author");
}

#[test]
fn test_format_entry_commit_hash_fallback() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry(
        "add new feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_commit_only_metadata()),
    );
    insta::assert_snapshot!(rollup.format_entry(&entry), @"#### add new feature ([abc1234](https://github.com/test-org/test-repo/commit/abc1234def5678)) by @author");
}

#[test]
fn test_format_entry_with_body() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry(
        "add connection pooling",
        "Connections are now pooled and reused.",
        ChangeType::Feature,
        false,
        None,
    );
    insta::assert_snapshot!(rollup.format_entry(&entry), @r"
        #### add connection pooling

        Connections are now pooled and reused.
        ");
}

#[test]
fn test_format_entry_with_multiline_body() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry(
        "add connection pooling",
        "Connections are now pooled and reused.\n\nThe pool size defaults to 10.",
        ChangeType::Feature,
        false,
        Some(make_pr(456)),
    );
    insta::assert_snapshot!(rollup.format_entry(&entry), @r###"
        #### add connection pooling ([#456](https://github.com/test-org/test-repo/pull/456)) by @author

        Connections are now pooled and reused.

        The pool size defaults to 10.
        "###);
}

#[test]
fn test_format_entry_cherry_pick() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entry = make_entry(
        "fix critical bug",
        "",
        ChangeType::Fix,
        false,
        Some(PrMetadata {
            number: Some(789),
            title: "PR #789".to_string(),
            authors: vec!["author".to_string()],
            commit_hash: "def456".to_string(),
            is_cherry_pick: true,
            cherry_picked_from: Some(123),
        }),
    );
    insta::assert_snapshot!(rollup.format_entry(&entry), @r"
#### fix critical bug ([#789](https://github.com/test-org/test-repo/pull/789)) by author

*Cherry-picked from [#123](https://github.com/test-org/test-repo/pull/123)*
");
}

#[test]
fn test_generate_version_changelog_single_feature() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entries = vec![make_entry(
        "add new feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(100)),
    )];
    insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "1.0.0"), @r###"
        ## [1.0.0]

        ### ✨ Features

        #### add new feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author
        "###);
}

#[test]
fn test_generate_version_changelog_multiple_types() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entries = vec![
        make_entry(
            "add feature A",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(101)),
        ),
        make_entry("fix bug B", "", ChangeType::Fix, false, Some(make_pr(102))),
        make_entry(
            "add feature C",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(103)),
        ),
    ];
    insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "1.1.0"), @r###"
        ## [1.1.0]

        ### ✨ Features

        #### add feature A ([#101](https://github.com/test-org/test-repo/pull/101)) by @author

        #### add feature C ([#103](https://github.com/test-org/test-repo/pull/103)) by @author


        ### 🐛 Bug Fixes

        #### fix bug B ([#102](https://github.com/test-org/test-repo/pull/102)) by @author
        "###);
}

#[test]
fn test_generate_version_changelog_with_breaking() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let entries = vec![
        make_entry(
            "rename Config::new to Config::builder",
            "Migration: Replace `Config::new()` with `Config::builder().build()`.",
            ChangeType::Breaking,
            true,
            Some(make_pr(200)),
        ),
        make_entry(
            "add helper method",
            "",
            ChangeType::Feature,
            false,
            Some(make_pr(201)),
        ),
    ];
    insta::assert_snapshot!(rollup.generate_version_changelog(&entries, "2.0.0"), @r###"
        ## [2.0.0]

        ### 💥 Breaking Changes

        #### rename Config::new to Config::builder ([#200](https://github.com/test-org/test-repo/pull/200)) by @author

        Migration: Replace `Config::new()` with `Config::builder().build()`.


        ### ✨ Features

        #### add helper method ([#201](https://github.com/test-org/test-repo/pull/201)) by @author
        "###);
}

#[test]
fn test_merge_entries_into_changelog_adds_new_entry() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let existing = r"# Changelog

## [1.0.0]

### ✨ Features

- existing feature ([#100])

";
    let new_entries = vec![make_entry(
        "new feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(101)),
    )];
    let result = rollup
        .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
        .unwrap();
    insta::assert_snapshot!(result, @"
    # Changelog

    ## [1.0.0]

    ### ✨ Features

    - existing feature ([#100])

    #### new feature ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
    ");
}

#[test]
fn test_merge_entries_into_changelog_adds_new_section() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let existing = r"# Changelog

## [1.0.0]

### ✨ Features

- existing feature ([#100])

";
    let new_entries = vec![make_entry(
        "fix a bug",
        "",
        ChangeType::Fix,
        false,
        Some(make_pr(101)),
    )];
    let result = rollup
        .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
        .unwrap();
    insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.0.0]

        ### ✨ Features

        - existing feature ([#100])

        ### 🐛 Bug Fixes

        #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
        "###);
}

#[test]
fn test_merge_entries_into_changelog_skips_exact_duplicates() {
    let existing = indoc! {"
        # Changelog

        ## [1.0.0]

        ### ✨ Features

        #### existing feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author
    "};
    let new_entries = vec![make_entry(
        "existing feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(100)),
    )];

    assert_eq!(merge(existing, &new_entries, "1.0.0"), existing);
}

#[test]
fn test_merge_adds_entry_whose_text_appears_in_another_entry() {
    let existing = indoc! {"
        # Changelog

        ## [1.0.0]

        ### ✨ Features

        #### add retry with backoff ([#100](https://github.com/test-org/test-repo/pull/100)) by @author
    "};
    let new_entries = vec![make_entry(
        "add retry",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(101)),
    )];

    insta::assert_snapshot!(merge(existing, &new_entries, "1.0.0"), @r"
    # Changelog

    ## [1.0.0]

    ### ✨ Features

    #### add retry with backoff ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

    #### add retry ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
    ");
}

#[test]
fn test_merge_entries_preserves_other_versions() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let existing = r"# Changelog

## [1.1.0]

### ✨ Features

- feature in 1.1 ([#200])

## [1.0.0]

### ✨ Features

- feature in 1.0 ([#100])

";
    let new_entries = vec![make_entry(
        "new feature",
        "",
        ChangeType::Feature,
        false,
        Some(make_pr(201)),
    )];
    let result = rollup
        .merge_entries_into_changelog(existing, &new_entries, "1.1.0")
        .unwrap();
    insta::assert_snapshot!(result, @"
    # Changelog

    ## [1.1.0]

    ### ✨ Features

    - feature in 1.1 ([#200])

    #### new feature ([#201](https://github.com/test-org/test-repo/pull/201)) by @author

    ## [1.0.0]

    ### ✨ Features

    - feature in 1.0 ([#100])
    ");
}

#[test]
fn test_merge_preserves_h4_entries_with_body() {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let existing = r#"# Changelog

## [1.0.0]

### 🔧 Other Changes

#### rename `error_metadata` to `error_metadata2` in public API ([#53](https://github.com/test-org/test-repo/pull/53)) by Bryn Cooke, GitHub, bryn

"#;
    let new_entries = vec![make_entry(
        "rename error_metadata2 to error_metadata",
        "Removes the `2` suffix from the registry function.",
        ChangeType::Other,
        false,
        Some(make_pr(73)),
    )];
    let result = rollup
        .merge_entries_into_changelog(existing, &new_entries, "1.0.0")
        .unwrap();
    insta::assert_snapshot!(result, @r###"
        # Changelog

        ## [1.0.0]

        ### 🔧 Other Changes

        #### rename `error_metadata` to `error_metadata2` in public API ([#53](https://github.com/test-org/test-repo/pull/53)) by Bryn Cooke, GitHub, bryn

        #### rename error_metadata2 to error_metadata ([#73](https://github.com/test-org/test-repo/pull/73)) by @author

        Removes the `2` suffix from the registry function.
        "###);
}

/// Merge `entries` into `existing` with a rollup for the test repository.
fn merge(existing: &str, entries: &[ChangelogEntry], version: &str) -> String {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    rollup
        .merge_entries_into_changelog(existing, entries, version)
        .expect("changelog has a section for the version")
}

fn new_fix() -> ChangelogEntry {
    make_entry("fix a bug", "", ChangeType::Fix, false, Some(make_pr(101)))
}

#[test]
fn test_merge_preserves_intro_paragraphs() {
    let existing = indoc! {"
        # Changelog

        All notable changes to **my-crate** will be documented in this file.

        > 1.0 removes the legacy API; see the [migration guide](https://example.com/migrate).

        <!-- curated by hand -->

        ## [1.0.0]

        ### 🐛 Bug Fixes

        #### fix the first bug ([#100](https://github.com/test-org/test-repo/pull/100)) by @author
    "};

    insta::assert_snapshot!(merge(existing, &[new_fix()], "1.0.0"), @r"
    # Changelog

    All notable changes to **my-crate** will be documented in this file.

    > 1.0 removes the legacy API; see the [migration guide](https://example.com/migrate).

    <!-- curated by hand -->

    ## [1.0.0]

    ### 🐛 Bug Fixes

    #### fix the first bug ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

    #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
    ");
}

#[test]
fn test_merge_preserves_code_block_in_existing_entry() {
    let existing = indoc! {"
        ## [1.0.0]

        ### 🐛 Bug Fixes

        #### fix the first bug ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

        Configure it like this:

        ```yaml
        ## not a heading
        limit: 10
        ```
    "};

    insta::assert_snapshot!(merge(existing, &[new_fix()], "1.0.0"), @r"
    ## [1.0.0]

    ### 🐛 Bug Fixes

    #### fix the first bug ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

    Configure it like this:

    ```yaml
    ## not a heading
    limit: 10
    ```

    #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author
    ");
}

#[test]
fn test_merge_leaves_older_releases_untouched() {
    let older_release = indoc! {"
        ## [0.9.0]

        ### ✨ Features

        - the cache is now
          - fast
          - small
    "};
    let existing =
        format!("## [1.0.0]\n\n### 🐛 Bug Fixes\n\n- fix the first bug\n\n{older_release}");

    let result = merge(&existing, &[new_fix()], "1.0.0");

    assert!(
        result.ends_with(&format!("\n\n{older_release}")),
        "older release changed:\n{result}"
    );
}

#[test]
fn test_merge_preserves_custom_section() {
    let existing = indoc! {"
        ## [1.0.0]

        ### ✨ Features

        #### add a feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

        ### 🙏 Thanks

        Thanks to everyone who tested the release candidates.
    "};

    insta::assert_snapshot!(merge(existing, &[new_fix()], "1.0.0"), @r"
    ## [1.0.0]

    ### ✨ Features

    #### add a feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

    ### 🐛 Bug Fixes

    #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author

    ### 🙏 Thanks

    Thanks to everyone who tested the release candidates.
    ");
}

#[test]
fn test_merge_orders_new_sections_deterministically() {
    let existing = indoc! {"
        ## [1.0.0]

        ### ✨ Features

        #### add a feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

        ### Notes

        Read the upgrade notes first.
    "};
    let new_entries = vec![
        make_entry(
            "speed up",
            "",
            ChangeType::Performance,
            false,
            Some(make_pr(102)),
        ),
        make_entry("fix a bug", "", ChangeType::Fix, false, Some(make_pr(101))),
        make_entry(
            "drop a thing",
            "",
            ChangeType::Breaking,
            true,
            Some(make_pr(103)),
        ),
    ];

    let results: std::collections::HashSet<_> = (0..10)
        .map(|_| merge(existing, &new_entries, "1.0.0"))
        .collect();

    assert_eq!(results.len(), 1, "merge output varies between runs");
    insta::assert_snapshot!(results.into_iter().next().unwrap(), @r"
    ## [1.0.0]

    ### 💥 Breaking Changes

    #### drop a thing ([#103](https://github.com/test-org/test-repo/pull/103)) by @author

    ### ✨ Features

    #### add a feature ([#100](https://github.com/test-org/test-repo/pull/100)) by @author

    ### 🐛 Bug Fixes

    #### fix a bug ([#101](https://github.com/test-org/test-repo/pull/101)) by @author

    ### ⚡ Performance

    #### speed up ([#102](https://github.com/test-org/test-repo/pull/102)) by @author

    ### Notes

    Read the upgrade notes first.
    ");
}

// Tests using FakeFileOps for filesystem operations

mod file_ops_tests {
    use super::*;
    use crate::services::FileOps;
    use std::path::{Path, PathBuf};

    fn test_ctx() -> Context {
        test_context_with_repo("test/repo").with_workspace_root(PathBuf::from("/workspace"))
    }

    #[test]
    fn test_preview_no_entries() {
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();
        let fs = FakeFileOps::new();

        let result = rollup
            .preview(Path::new("/workspace/my-crate"), "1.0.0", &fs)
            .unwrap();

        assert_eq!(result, "No changelog entries found.");
    }

    #[test]
    fn test_preview_with_entries() {
        let fs = FakeFileOps::with_files([(
            "/workspace/my-crate/changesets/feature.md",
            "---\ntype: feat\ndescription: add cool feature\n---\n",
        )]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        let result = rollup
            .preview(Path::new("/workspace/my-crate"), "1.0.0", &fs)
            .unwrap();

        assert!(result.contains("## [1.0.0]"));
        assert!(result.contains("add cool feature"));
        assert!(result.contains("Features"));
    }

    #[test]
    fn test_rollup_dry_run_does_not_modify_files() {
        let fs = FakeFileOps::with_files([(
            "/workspace/my-crate/changesets/feature.md",
            "---\ntype: feat\ndescription: new feature\n---\n",
        )]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        rollup
            .rollup(Path::new("my-crate"), "1.0.0", true, &fs)
            .unwrap();

        // Changeset file should still exist
        assert!(fs.exists(Path::new("/workspace/my-crate/changesets/feature.md")));
        // Changelog should not be created
        assert!(!fs.exists(Path::new("/workspace/my-crate/CHANGELOG.md")));
    }

    #[test]
    fn test_rollup_creates_changelog() {
        let fs = FakeFileOps::with_files([(
            "/workspace/my-crate/changesets/feature.md",
            "---\ntype: feat\ndescription: add feature\n---\n",
        )]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        rollup
            .rollup(Path::new("my-crate"), "1.0.0", false, &fs)
            .unwrap();

        // Changelog should be created
        assert!(fs.exists(Path::new("/workspace/my-crate/CHANGELOG.md")));
        let content = fs
            .get(Path::new("/workspace/my-crate/CHANGELOG.md"))
            .unwrap();
        assert!(content.contains("## [1.0.0]"));
        assert!(content.contains("add feature"));
    }

    #[test]
    fn test_rollup_deletes_processed_changesets() {
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/changesets/feature.md",
                "---\ntype: feat\ndescription: feature\n---\n",
            ),
            (
                "/workspace/my-crate/changesets/fix.md",
                "---\ntype: fix\ndescription: bugfix\n---\n",
            ),
        ]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        rollup
            .rollup(Path::new("my-crate"), "1.0.0", false, &fs)
            .unwrap();

        // Changeset files should be deleted
        assert!(!fs.exists(Path::new("/workspace/my-crate/changesets/feature.md")));
        assert!(!fs.exists(Path::new("/workspace/my-crate/changesets/fix.md")));
    }

    #[test]
    fn test_rollup_appends_to_existing_changelog() {
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/CHANGELOG.md",
                "# Changelog\n\n## [0.1.0]\n\n### ✨ Features\n\n- initial release\n",
            ),
            (
                "/workspace/my-crate/changesets/feature.md",
                "---\ntype: feat\ndescription: new feature\n---\n",
            ),
        ]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        rollup
            .rollup(Path::new("my-crate"), "0.2.0", false, &fs)
            .unwrap();

        let content = fs
            .get(Path::new("/workspace/my-crate/CHANGELOG.md"))
            .unwrap();
        // New version should be added
        assert!(content.contains("## [0.2.0]"));
        // Old version should still exist
        assert!(content.contains("## [0.1.0]"));
        assert!(content.contains("initial release"));
    }

    #[test]
    fn test_rollup_no_entries() {
        let fs = FakeFileOps::new();
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        let result = rollup
            .rollup(Path::new("my-crate"), "1.0.0", false, &fs)
            .unwrap();

        assert_eq!(result, "No changelog entries found.");
    }

    #[test]
    fn test_smart_merge_adds_entries_to_existing_section() {
        let fs = FakeFileOps::with_files([
            (
                "/workspace/my-crate/CHANGELOG.md",
                r#"# Changelog

## [1.0.0]

### ✨ Features

- existing feature
"#,
            ),
            (
                "/workspace/my-crate/changesets/new-feature.md",
                "---\ntype: feat\ndescription: new feature\n---\n",
            ),
        ]);
        let ctx = test_ctx();
        let rollup = ChangelogRollup::new(&ctx).unwrap();

        rollup
            .smart_merge(Path::new("my-crate"), "1.0.0", &fs)
            .unwrap();

        let content = fs
            .get(Path::new("/workspace/my-crate/CHANGELOG.md"))
            .unwrap();
        assert!(content.contains("existing feature"));
        assert!(content.contains("new feature"));
        // Changeset should be deleted
        assert!(!fs.exists(Path::new("/workspace/my-crate/changesets/new-feature.md")));
    }
}

/// Check a changeset whose body starts on line 6, after four lines of frontmatter and a blank line
fn check_changeset_body(body: &str) -> Option<String> {
    let ctx = test_context_with_repo("test-org/test-repo");
    let rollup = ChangelogRollup::new(&ctx).unwrap();
    let content = format!("---\ntype: feat\ndescription: add feature\n---\n\n{body}");
    let changeset = crate::support::changeset::parse(&content).unwrap();
    rollup
        .check_body(changeset)
        .map(|problem| problem.to_string())
}

#[test]
fn test_check_body_rejects_body_that_swallows_the_next_entry() {
    let problem =
        check_changeset_body("Some description.\n\n<!-- a comment that is never closed\n").unwrap();

    assert!(
        problem.starts_with("Line 8: the HTML block that starts here"),
        "{problem}"
    );
    assert!(
        problem.contains("swallow the entries that follow"),
        "{problem}"
    );
}

#[test]
fn test_check_body_accepts_list_item_with_before_and_after_code_blocks() {
    let body = indoc::indoc! {"
        For application developers:
        - `InMemoryConfig::limit` is no longer optional. Use `InMemoryConfig::default()`.

          Before:

          ```rust
          let config = InMemoryConfig::<256> { limit: None };
          ```

          After:

          ```rust
          let config = InMemoryConfig::<256>::default();
          ```

        For end users:
        - The `limit` option no longer accepts `null`.
    "};

    assert_eq!(check_changeset_body(body), None);
}

#[test]
fn test_check_body_accepts_tables_lists_links_and_low_headings() {
    let body = indoc::indoc! {"
        | Option | Default |
        |--------|---------|
        | `retries` | 3 |

        ##### Migrating

        1. Update the dependency.
        2. Replace the removed options:
           - `retries` becomes `retry.attempts`

        See the [migration guide](https://example.com/migrate) for details.
    "};

    assert_eq!(check_changeset_body(body), None);
}
