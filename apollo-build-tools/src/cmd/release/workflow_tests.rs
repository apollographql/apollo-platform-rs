//! End-to-end workflow sequence tests
//!
//! Each test mirrors a CI workflow by running its commands in sequence on a shared
//! Context. The cloneable fakes allow inspecting the aggregate state after all steps
//! complete, catching bugs that command-level unit tests cannot — for example, a tag
//! format mismatch between the command that creates a tag and the command that reads it.

#[cfg(test)]
mod tests {
    use crate::PublishStrategy;
    use crate::cmd::release::{
        branch_releases::BranchReleasesCmd, cargo_publish::CargoPublishCmd,
        github_release::GithubReleaseCmd, manifest::ReleaseManifest, rc_create::RcCreateCmd,
        rc_tag::RcTagCmd, reconcile::ReconcileCmd, tag::TagCmd, update::UpdateCmd,
    };
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{Context, CrateMeta, GitOps, PublishConfig};
    use std::path::Path;

    const RELEASE_BRANCH: &str = "release/my-crate@1.0.0";
    const RC_BRANCH: &str = "release/my-crate@1.0.0-rc";
    const OLD_TOML: &str = "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n";
    const MANIFEST_PATH: &str = "/test/workspace/.release.json";

    const MANIFEST_JSON: &str = r#"{"branch":"release/my-crate@1.0.0","primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;

    fn workspace_files() -> FakeFileOps {
        FakeFileOps::with_files([
            (
                "/test/workspace/.release.toml",
                "[strategy]\npublish = \"registry\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"1.0.0\"\n",
            ),
            (
                "/test/workspace/crates/my-crate/CHANGELOG.md",
                "## 1.0.0\n\n### Features\n\n- initial release\n",
            ),
            (MANIFEST_PATH, MANIFEST_JSON),
        ])
    }

    /// Workspace files used by the `update` command's new-branch path.
    /// Cargo.toml has the *old* version (0.9.0); update bumps it to 1.0.0.
    fn update_workspace_files() -> FakeFileOps {
        FakeFileOps::with_files([
            (
                "/test/workspace/.release.toml",
                "[strategy]\npublish = \"crates-io\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n",
            ),
        ])
    }

    fn metadata_at(version: &str) -> FakeMetadataOps {
        FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version(version))
    }

    fn git_with_version_bump() -> FakeGitOps {
        FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH])
            .with_changed_files(["crates/my-crate/Cargo.toml"])
            .with_file_content("origin/main", "crates/my-crate/Cargo.toml", OLD_TOML)
            .with_file_content(RELEASE_BRANCH, ".release.json", MANIFEST_JSON)
    }

    fn registry_publish() -> PublishConfig {
        PublishConfig {
            strategy: Some(PublishStrategy::Registry),
            registry_name: Some("test-registry".to_string()),
        }
    }

    /// Simulates `release-publish.yml`: tag → cargo-publish → github-release → reconcile.
    ///
    /// Verifies that the full sequence runs without error and that the correct artifacts
    /// are produced: final tag pushed, crate published, GitHub release created, and
    /// reconciliation PR opened targeting main.
    #[test]
    fn test_publish_workflow_sequence() {
        let git = git_with_version_bump();
        let git_ref = git.clone();

        let cargo = FakeCargoOps::new();
        let cargo_ref = cargo.clone();

        let github = FakeGithubOps::new();
        let github_ref = github.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            cargo,
            github,
            workspace_files(),
            metadata_at("1.0.0"),
            FakeSemverOps::new(),
        )
        .with_publish_config(registry_publish());

        // Step 1: push final tags (release-publish.yml push-tags job)
        TagCmd {
            branch: Some(RELEASE_BRANCH.into()),
            push: true,
            dry_run: false,
        }
        .run(&ctx)
        .expect("tag step failed");

        // Step 2: publish to registry (cargo-publish job)
        CargoPublishCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("cargo-publish step failed");

        // Step 3: create GitHub releases (create-releases job)
        GithubReleaseCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("github-release step failed");

        // Step 4: open reconciliation PR (create-releases job, second command)
        ReconcileCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("reconcile step failed");

        // Final tag must have been pushed
        assert!(
            git_ref
                .pushed_tags()
                .contains(&"my-crate@1.0.0".to_string()),
            "expected my-crate@1.0.0 in pushed_tags, got: {:?}",
            git_ref.pushed_tags()
        );

        // Crate must have been published to the registry
        assert!(
            cargo_ref
                .published()
                .contains(&("my-crate".into(), "test-registry".into())),
            "expected my-crate published to test-registry, got: {:?}",
            cargo_ref.published()
        );

        // GitHub release must have been created for the tag
        assert!(
            github_ref
                .created_releases()
                .iter()
                .any(|(tag, ..)| tag == "my-crate@1.0.0"),
            "expected GitHub release for my-crate@1.0.0, got: {:?}",
            github_ref.created_releases()
        );

        // Reconciliation PR must target main
        assert!(
            github_ref
                .created_prs()
                .iter()
                .any(|(base, ..)| base == "main"),
            "expected reconcile PR targeting main, got: {:?}",
            github_ref.created_prs()
        );
    }

    /// Simulates `release-rc.yml`: rc-create → CI → rc-tag.
    ///
    /// The RC branch gains another commit while CI runs. rc-tag must still tag the
    /// commit rc-create produced, since that is the commit CI tested.
    #[test]
    fn test_rc_sequence_tags_the_commit_rc_create_produced() {
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);
        let git_ref = git.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            workspace_files(),
            metadata_at("1.0.0-rc.1"),
            FakeSemverOps::new(),
        )
        .with_publish_config(registry_publish());

        // create-rc-branch job
        RcCreateCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("rc-create step failed");
        let rc_sha = git_ref.head_sha().unwrap();

        // Someone pushes to the RC branch while CI runs
        ctx.git.commit("untested change").unwrap();
        assert_ne!(git_ref.head_sha().unwrap(), rc_sha);

        // push-tags job
        RcTagCmd {
            branch: Some(RC_BRANCH.into()),
            commit: rc_sha.clone(),
            dry_run: false,
        }
        .run(&ctx)
        .expect("rc-tag step failed");

        assert_eq!(git_ref.pushed_tags(), ["my-crate@1.0.0-rc.1"]);
        assert_eq!(git_ref.tag_target("my-crate@1.0.0-rc.1"), Some(rc_sha));
    }

    /// Regression test for the RC tag format bug.
    ///
    /// When RC.1 already exists as a tag, a second RC run should push RC.2.
    /// The bug was that next_rc_number searched for `crate-vversion-rc.*` (old format)
    /// while tags are created as `crate@version-rc.N` — so RC number was always 1,
    /// and the second run would try to push a duplicate tag.
    #[test]
    fn test_rc_sequence_second_run_pushes_rc2() {
        let rc2_toml = "[package]\nname = \"my-crate\"\nversion = \"1.0.0-rc.2\"\n";
        let fs = FakeFileOps::with_files([
            (
                "/test/workspace/.release.toml",
                "[strategy]\npublish = \"registry\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            ("/test/workspace/crates/my-crate/Cargo.toml", rc2_toml),
            (
                "/test/workspace/crates/my-crate/CHANGELOG.md",
                "## 1.0.0-rc.2\n\n### Features\n\n- initial release\n",
            ),
            (MANIFEST_PATH, MANIFEST_JSON),
        ]);

        let git = FakeGitOps::new()
            .with_current_branch(RC_BRANCH)
            .with_branches([RC_BRANCH])
            // RC.1 tag already exists from the previous run
            .with_tags(["my-crate@1.0.0-rc.1"]);
        git.commit("release: my-crate v1.0.0-rc.2").unwrap();
        let rc_sha = git.head_sha().unwrap();
        let git_ref = git.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata_at("1.0.0-rc.2"),
            FakeSemverOps::new(),
        );

        RcTagCmd {
            branch: Some(RC_BRANCH.into()),
            commit: rc_sha,
            dry_run: false,
        }
        .run(&ctx)
        .expect("rc-tag step failed");

        let pushed = git_ref.pushed_tags();

        assert!(
            pushed.contains(&"my-crate@1.0.0-rc.2".to_string()),
            "expected my-crate@1.0.0-rc.2 in pushed_tags, got: {:?}",
            pushed
        );
        assert!(
            !pushed.contains(&"my-crate@1.0.0-rc.1".to_string()),
            "RC.1 must not be pushed again, got: {:?}",
            pushed
        );
    }

    // ─── Manifest lifecycle tests ──────────────────────────────────────────────

    /// `release update` (initial run) writes `.release.json` to the release branch
    /// as a separate commit before creating the final branch.
    #[test]
    fn test_update_writes_manifest() {
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);
        let fs = update_workspace_files();
        let fs_ref = fs.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata_at("0.9.0"),
            FakeSemverOps::new(),
        );

        UpdateCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        }
        .run(&ctx)
        .expect("update step failed");

        let manifest_content = fs_ref
            .get(Path::new(MANIFEST_PATH))
            .expect(".release.json should exist after update");

        let manifest: ReleaseManifest =
            serde_json::from_str(&manifest_content).expect("manifest should be valid JSON");

        assert_eq!(manifest.primary_crate, "my-crate");
        assert_eq!(manifest.version, "1.0.0");
        assert_eq!(manifest.releases.len(), 1);
        assert_eq!(manifest.releases[0].name, "my-crate");
        assert_eq!(manifest.releases[0].version, "1.0.0");
    }

    /// The full publish sequence reads crate scope from the manifest rather than
    /// re-deriving it from git history.
    ///
    /// The FakeGitOps has no changed_files or file_content configured — so any attempt
    /// to use create_release_plan_from_git would return an error. The manifest is the
    /// only source of truth, and the test verifies all four publish steps succeed.
    #[test]
    fn test_publish_workflow_uses_manifest() {
        let manifest_json = r#"{
            "primary_crate": "my-crate",
            "version": "1.0.0",
            "releases": [{"name": "my-crate", "version": "1.0.0"}]
        }"#;

        let fs = FakeFileOps::with_files([
            (
                "/test/workspace/.release.toml",
                "[strategy]\npublish = \"registry\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"1.0.0\"\n",
            ),
            (
                "/test/workspace/crates/my-crate/CHANGELOG.md",
                "## 1.0.0\n\n### Features\n\n- initial release\n",
            ),
            (MANIFEST_PATH, manifest_json),
        ]);
        let fs_ref = fs.clone();

        // No git diff info — would fail if commands tried to use create_release_plan_from_git.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH])
            .with_file_content(RELEASE_BRANCH, ".release.json", MANIFEST_JSON);
        let git_ref = git.clone();

        let cargo = FakeCargoOps::new();
        let cargo_ref = cargo.clone();

        let github = FakeGithubOps::new();
        let github_ref = github.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            cargo,
            github,
            fs,
            metadata_at("1.0.0"),
            FakeSemverOps::new(),
        )
        .with_publish_config(registry_publish());

        TagCmd {
            branch: Some(RELEASE_BRANCH.into()),
            push: true,
            dry_run: false,
        }
        .run(&ctx)
        .expect("tag step failed");

        CargoPublishCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("cargo-publish step failed");

        GithubReleaseCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("github-release step failed");

        ReconcileCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("reconcile step failed");

        // Correct tag pushed — name came from manifest, not git diff.
        assert!(
            git_ref
                .pushed_tags()
                .contains(&"my-crate@1.0.0".to_string()),
            "expected my-crate@1.0.0 pushed, got: {:?}",
            git_ref.pushed_tags()
        );

        // Correct crate published.
        assert!(
            cargo_ref
                .published()
                .contains(&("my-crate".into(), "test-registry".into())),
            "expected my-crate published, got: {:?}",
            cargo_ref.published()
        );

        // GitHub release created for the correct tag.
        assert!(
            github_ref
                .created_releases()
                .iter()
                .any(|(tag, ..)| tag == "my-crate@1.0.0"),
            "expected GitHub release for my-crate@1.0.0, got: {:?}",
            github_ref.created_releases()
        );

        // Manifest must be gone after reconcile — it should not reach main.
        assert!(
            fs_ref.get(Path::new(MANIFEST_PATH)).is_none(),
            ".release.json must be deleted by reconcile before PR to main is opened"
        );
    }

    /// `reconcile` removes `.release.json` before opening the PR to main,
    /// so the file never lands on main even if it was present on the release branch.
    #[test]
    fn test_reconcile_deletes_manifest() {
        let manifest_json = r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;

        let fs = FakeFileOps::with_files([(MANIFEST_PATH, manifest_json)]);
        let fs_ref = fs.clone();

        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH])
            .with_file_content(RELEASE_BRANCH, ".release.json", manifest_json);

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );

        assert!(
            fs_ref.get(Path::new(MANIFEST_PATH)).is_some(),
            "manifest must be present before reconcile"
        );

        ReconcileCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("reconcile step failed");

        assert!(
            fs_ref.get(Path::new(MANIFEST_PATH)).is_none(),
            ".release.json must not exist after reconcile"
        );
    }

    /// `rc_create` reads the manifest written by `release update` to the release
    /// branch, so no git diff is needed to determine the crate list.
    ///
    /// No `changed_files` are configured — `create_release_plan` would return an
    /// empty plan. The test proves rc_create takes the manifest path and creates
    /// the RC branch.
    #[test]
    fn test_rc_create_uses_manifest() {
        let manifest_json = r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;

        let fs = FakeFileOps::with_files([
            (
                "/test/workspace/.release.toml",
                "[strategy]\npublish = \"registry\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n",
            ),
            (MANIFEST_PATH, manifest_json),
        ]);

        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);
        let git_ref = git.clone();

        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata_at("0.9.0"),
            FakeSemverOps::new(),
        )
        .with_publish_config(PublishConfig {
            strategy: Some(PublishStrategy::Registry),
            registry_name: Some("test-registry".to_string()),
        });

        RcCreateCmd {
            branch: Some(RELEASE_BRANCH.into()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("rc_create should succeed when manifest is present");

        // The RC branch must have been created
        assert!(
            git_ref
                .branches_snapshot()
                .iter()
                .any(|b| b.ends_with("-rc")),
            "an RC branch should have been created, got: {:?}",
            git_ref.branches_snapshot()
        );

        // The commit message should include the RC version
        let commits = git_ref.commits();
        assert!(
            commits.iter().any(|c| c.contains("rc.1")),
            "commit should reference rc.1, got: {:?}",
            commits
        );
    }

    /// `branch_releases` reads the manifest when present and outputs the crate list,
    /// bypassing the PR body HTML comment parsing entirely.
    #[test]
    fn test_branch_releases_uses_manifest() {
        let manifest_json = r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"},{"name":"my-crate-derive","version":"1.0.0"}]}"#;

        let fs = FakeFileOps::with_files([(MANIFEST_PATH, manifest_json)]);

        // No GitHub PR configured — would fail if the PR-body fallback path ran.
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );

        // Should succeed using manifest data, without hitting GitHub API.
        BranchReleasesCmd {
            branch: RELEASE_BRANCH.into(),
        }
        .run(&ctx)
        .expect("branch_releases should succeed when manifest is present");
    }
}
