//! Merge-back regression tests against real git repositories
//!
//! A squash merge applies the PR as a three-way merge from the fork point, so
//! whether a cherry-picked changeset survives on main depends on git's merge
//! behaviour. These tests run `ci prep` and `ci merge-back` against a local origin
//! and squash-merge their PRs with git itself.

#[cfg(test)]
mod tests {
    use crate::cmd::release::manifest::{Pick, ReleaseManifest};
    use crate::cmd::release::test_repo::TestRepo;
    use crate::cmd::release::{merge_back::MergeBackCmd, prep::PrepCmd};
    use crate::services::RealGitOps;
    use crate::workspace::Workspace;

    const RELEASE_BRANCH: &str = "release/quiet-lagoon";
    const RECONCILE_BRANCH: &str = "reconcile/quiet-lagoon";

    fn changeset(change_type: &str, description: &str) -> String {
        format!("---\ntype: {change_type}\ndescription: {description}\n---\n")
    }

    /// Main gains a fix after the release branch is cut; the fix is cherry-picked
    /// by hand and released. Returns the fix's SHA on main.
    fn publish_release_with_manual_pick(repo: &TestRepo) -> String {
        repo.write("Cargo.toml", "[workspace]\nmembers = [\"core\"]\n");
        repo.write(
            ".build-tools/config.toml",
            "version = 1\n[strategy]\npublish = \"crates-io\"\n",
        );
        repo.write(
            "core/Cargo.toml",
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\n",
        );
        repo.write("core/src/lib.rs", "");
        repo.commit("feat(core): initial release (#1)");
        repo.git(&["tag", "core@0.1.0"]);

        repo.write("core/src/thing.rs", "pub fn thing() {}\n");
        repo.write(
            "core/changesets/add-thing.md",
            &changeset("feat", "add thing"),
        );
        repo.commit("feat(core): add thing (#2)");
        repo.git(&["push", "origin", "main", "--tags"]);

        repo.git(&["checkout", "-b", RELEASE_BRANCH]);
        repo.git(&["push", "-u", "origin", RELEASE_BRANCH]);

        // Main moves on, so the cherry-pick below gets a different parent and SHA.
        repo.git(&["checkout", "main"]);
        repo.write("README.md", "Shared libraries\n");
        repo.commit("docs: add readme (#3)");
        repo.write("core/src/fix.rs", "pub fn fix() {}\n");
        repo.write(
            "core/changesets/fix-one.md",
            &changeset("fix", "fix bug one"),
        );
        let fix = repo.commit("fix(core): fix bug one (#4)");
        repo.git(&["push", "origin", "main"]);

        // A plain cherry-pick, without `-x`, as a maintainer might do by hand.
        repo.git(&["checkout", RELEASE_BRANCH]);
        repo.git(&["cherry-pick", &fix]);
        repo.git(&["push", "origin", RELEASE_BRANCH]);

        let ctx = repo.context();
        PrepCmd {
            releases: Some("core@0.2.0".to_string()),
            dry_run: false,
            create_pr: false,
        }
        .run(&ctx)
        .expect("update failed");

        repo.git(&["checkout", RELEASE_BRANCH]);
        repo.squash_merge(
            &format!("{RELEASE_BRANCH}-prep"),
            "release: core v0.2.0 (#5)",
        );
        repo.git(&["tag", "core@0.2.0"]);
        repo.git(&["push", "origin", RELEASE_BRANCH, "--tags"]);
        fix
    }

    fn merge_back(repo: &TestRepo) -> miette::Result<()> {
        MergeBackCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run(&repo.context())
    }

    /// Squash-merge the merge-back PR into main, as GitHub does.
    fn land_merge_back_pr(repo: &TestRepo) {
        repo.git(&["checkout", "main"]);
        repo.squash_merge(
            RECONCILE_BRANCH,
            "chore(reconcile): core v0.2.0 release (#6)",
        );
    }

    /// Publish the release, then squash-merge its merge-back PR into main.
    fn release_with_manual_pick(repo: &TestRepo) -> String {
        let fix = publish_release_with_manual_pick(repo);
        merge_back(repo).expect("merge-back failed");
        land_merge_back_pr(repo);
        fix
    }

    #[test]
    fn squash_merged_merge_back_leaves_no_released_changesets_on_main() {
        let repo = TestRepo::new();

        release_with_manual_pick(&repo);

        assert_eq!(repo.changesets_on_disk(), Vec::<String>::new());
        assert!(
            std::fs::read_to_string(repo.work().join("core/Cargo.toml"))
                .unwrap()
                .contains("version = \"0.2.0\"")
        );
    }

    #[test]
    fn release_tag_records_consumed_changesets_and_picks() {
        let repo = TestRepo::new();

        let fix = release_with_manual_pick(&repo);

        let manifest = ReleaseManifest::read_at(&RealGitOps::new(repo.work()), "core@0.2.0")
            .unwrap()
            .unwrap();
        assert_eq!(
            manifest.consumed_changesets,
            ["core/changesets/add-thing.md", "core/changesets/fix-one.md"]
        );
        assert_eq!(
            manifest.picks,
            [Pick {
                source_sha: fix,
                source_pr: Some(4),
            }]
        );
    }

    #[test]
    fn next_plan_skips_a_fix_the_last_release_picked() {
        let repo = TestRepo::new();

        let fix = release_with_manual_pick(&repo);

        let workspace = Workspace::load_from_metadata(&repo.context()).unwrap();
        let core = workspace.get_crate("core").unwrap();
        assert_eq!(core.last_tag.as_deref(), Some("core@0.2.0"));
        assert!(
            core.commits_since_tag.iter().all(|c| c.hash != fix),
            "picked fix still counted: {:?}",
            core.commits_since_tag
        );
        assert!(!core.has_changes());
    }

    #[test]
    fn conflicting_merge_back_resumes_from_a_pushed_reconcile_branch() {
        let repo = TestRepo::new();
        publish_release_with_manual_pick(&repo);
        // The release branch and main both add README.md, so merging main conflicts.
        repo.git(&["checkout", RELEASE_BRANCH]);
        repo.write("README.md", "Release notes\n");
        repo.commit("docs: add release readme (#7)");
        repo.git(&["push", "origin", RELEASE_BRANCH]);

        let error = merge_back(&repo)
            .expect_err("merge should conflict")
            .to_string();

        assert!(error.contains("conflicts in:\n  README.md\n"), "{error}");
        assert!(
            error.contains("git switch -c reconcile/quiet-lagoon origin/release/quiet-lagoon"),
            "{error}"
        );
        assert_eq!(repo.git(&["branch", "--show-current"]), RELEASE_BRANCH);
        assert_eq!(repo.git(&["status", "--porcelain"]), "");
        assert!(!repo.try_git(&["rev-parse", "--verify", RECONCILE_BRANCH]));

        // Follow the recovery steps, then drop the local branch as a fresh
        // CI checkout would have only the pushed one.
        repo.git(&["fetch", "origin"]);
        repo.git(&[
            "switch",
            "-c",
            RECONCILE_BRANCH,
            &format!("origin/{RELEASE_BRANCH}"),
        ]);
        assert!(!repo.try_git(&["merge", "origin/main"]));
        repo.write("README.md", "Shared libraries\n");
        repo.git(&["add", "README.md"]);
        repo.git(&["commit", "--no-edit"]);
        repo.git(&["push", "-u", "origin", RECONCILE_BRANCH]);
        repo.git(&["switch", RELEASE_BRANCH]);
        repo.git(&["branch", "-D", RECONCILE_BRANCH]);

        merge_back(&repo).expect("re-run should resume the pushed branch");
        land_merge_back_pr(&repo);

        assert_eq!(repo.changesets_on_disk(), Vec::<String>::new());
        assert_eq!(
            std::fs::read_to_string(repo.work().join("README.md")).unwrap(),
            "Shared libraries\n"
        );
    }

    #[test]
    fn merge_back_failure_that_is_not_a_conflict_reports_gits_error() {
        let repo = TestRepo::new();
        publish_release_with_manual_pick(&repo);
        // Without origin/main there is nothing to merge, so git fails before
        // any merge starts.
        repo.git(&["update-ref", "-d", "refs/remotes/origin/main"]);

        let error = merge_back(&repo)
            .expect_err("merge should fail")
            .to_string();

        assert!(error.contains("not something we can merge"), "{error}");
        assert!(!error.contains("conflicts"), "{error}");
        assert_eq!(repo.git(&["branch", "--show-current"]), RELEASE_BRANCH);
        assert!(!repo.try_git(&["rev-parse", "--verify", RECONCILE_BRANCH]));
    }
}
