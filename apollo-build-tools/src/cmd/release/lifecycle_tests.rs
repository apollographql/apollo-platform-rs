//! A whole release against a real local origin
//!
//! Runs the maintainer commands as a maintainer would and, for each workflow they
//! dispatch, the `release ci` steps that workflow runs, in its order: start, prep, rc,
//! ship and merge-back. GitHub and publishing are faked; git and `cargo metadata` are real,
//! so each step sees the versions the branch it runs on carries. It runs once with the
//! default release settings and once with a different trunk, tag template and RC naming.

#[cfg(test)]
mod tests {
    use crate::cmd::release::choices::ChoiceArgs;
    use crate::cmd::release::test_repo::TestRepo;
    use crate::cmd::release::{
        crates_publish::CratesPublishCmd, github_release::GithubReleaseCmd,
        merge_back::MergeBackCmd, prep::PrepCmd, rc::RcCmd, rc_build::RcBuildCmd, rc_tag::RcTagCmd,
        ship::ShipCmd, start::StartCmd, tag::TagCmd,
    };
    use crate::services::fake::{FakeCargoOps, FakeGithubOps};
    use crate::services::{Context, PrState, RealMetadataOps};
    use crate::support::interactive::Interactivity;

    const RELEASE_BRANCH: &str = "release/quiet-lagoon";
    const PREP_BRANCH: &str = "release/quiet-lagoon-prep";
    const RC_BRANCH: &str = "release/quiet-lagoon-rc";

    /// The release settings a run uses, and the names they give `core`'s branches and tags.
    struct Names {
        trunk: &'static str,
        settings: &'static str,
        tag: fn(&str) -> String,
        first_rc: &'static str,
    }

    const DEFAULT_NAMES: Names = Names {
        trunk: "main",
        settings: "",
        tag: |version| format!("core@{version}"),
        first_rc: "0.2.0-rc.1",
    };

    const CONFIGURED_NAMES: Names = Names {
        trunk: "dev",
        settings: "[branches]\ntrunk = \"dev\"\n\
                   [tags]\ntemplate = \"v{version}-{crate}\"\n\
                   [prerelease]\nidentifier = \"beta\"\nfirst = 0\n",
        tag: |version| format!("v{version}-core"),
        first_rc: "0.2.0-beta.0",
    };

    fn context(repo: &TestRepo, github: &FakeGithubOps, cargo: &FakeCargoOps) -> Context {
        let mut ctx = repo.context();
        ctx.github = Box::new(github.clone());
        ctx.cargo = Box::new(cargo.clone());
        ctx.metadata = Box::new(RealMetadataOps::new(repo.work()));
        ctx
    }

    /// The workflow `github` was asked to dispatch, with its inputs, as the only one.
    fn dispatched(github: &FakeGithubOps) -> (String, Vec<(String, String)>) {
        let mut workflows = github.triggered_workflows();
        assert_eq!(workflows.len(), 1, "{workflows:?}");
        workflows.remove(0)
    }

    fn input<'a>(inputs: &'a [(String, String)], name: &str) -> &'a str {
        inputs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
            .unwrap_or_else(|| panic!("no input {name} in {inputs:?}"))
    }

    fn on_origin(repo: &TestRepo, git_ref: &str) -> bool {
        repo.try_git(&["ls-remote", "--exit-code", "origin", git_ref])
    }

    fn tagged_commit_on_origin(repo: &TestRepo, tag: &str) -> String {
        repo.git(&["fetch", "origin", "--tags", "--force"]);
        repo.git(&["rev-parse", &format!("{tag}^{{commit}}")])
    }

    /// `core` 0.1.0 is released, and the trunk has gained a feature with a changeset since.
    fn workspace_with_a_change(repo: &TestRepo, names: &Names) {
        repo.write("Cargo.toml", "[workspace]\nmembers = [\"core\"]\n");
        repo.write(
            ".build-tools/config.toml",
            &format!(
                "version = 1\n[strategy]\npublish = \"crates-io\"\n{}",
                names.settings
            ),
        );
        repo.write(
            "core/Cargo.toml",
            "[package]\nname = \"core\"\nversion = \"0.1.0\"\n",
        );
        repo.write("core/src/lib.rs", "");
        repo.commit("feat(core): initial release (#1)");
        repo.git(&["tag", &(names.tag)("0.1.0")]);
        repo.write("core/src/thing.rs", "pub fn thing() {}\n");
        repo.write(
            "core/changesets/add-thing.md",
            "---\ntype: feat\ndescription: add thing\n---\n",
        );
        repo.commit("feat(core): add thing (#2)");
        repo.git(&["push", "origin", names.trunk, "--tags"]);
    }

    #[test]
    fn a_release_runs_from_start_to_merge_back() {
        release_from_start_to_merge_back(&DEFAULT_NAMES);
    }

    #[test]
    fn a_release_follows_the_configured_trunk_tags_and_rc_names() {
        release_from_start_to_merge_back(&CONFIGURED_NAMES);
    }

    fn release_from_start_to_merge_back(names: &Names) {
        let repo = TestRepo::with_trunk(names.trunk);
        workspace_with_a_change(&repo, names);
        let cargo = FakeCargoOps::new();

        // `release start core` dispatches release-prep.yml with the release's slug.
        let github = FakeGithubOps::new();
        StartCmd {
            crate_name: Some("core".to_string()),
            git_ref: None,
            dry_run: false,
            force: false,
            choices: ChoiceArgs::default(),
        }
        .run_non_interactive(
            &context(&repo, &github, &cargo),
            Interactivity::AcceptDefaults,
            RELEASE_BRANCH.into(),
        )
        .expect("release start failed");
        let (workflow, inputs) = dispatched(&github);
        assert_eq!(workflow, "release-prep.yml");
        assert_eq!(input(&inputs, "release"), "quiet-lagoon");
        assert_eq!(input(&inputs, "releases"), "core@0.2.0");
        assert_eq!(input(&inputs, "ref"), names.trunk);

        // release-prep.yml: branch from the ref, then `release ci prep --create-pr`.
        let github = FakeGithubOps::new();
        repo.git(&["checkout", "-b", RELEASE_BRANCH, input(&inputs, "ref")]);
        PrepCmd {
            releases: Some(input(&inputs, "releases").to_string()),
            dry_run: false,
            create_pr: true,
        }
        .run(&context(&repo, &github, &cargo))
        .expect("release ci prep failed");
        assert!(on_origin(&repo, RELEASE_BRANCH));
        assert!(on_origin(&repo, PREP_BRANCH));
        let prs = github.created_prs();
        assert_eq!(
            (prs[0].0.as_str(), prs[0].1.as_str()),
            (RELEASE_BRANCH, PREP_BRANCH)
        );

        // `release rc` dispatches release-rc.yml, which builds the RC branch and tags
        // the commit it built.
        let github = FakeGithubOps::new();
        RcCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run_non_interactive(&context(&repo, &github, &cargo))
        .expect("release rc failed");
        let (workflow, inputs) = dispatched(&github);
        assert_eq!(workflow, "release-rc.yml");
        assert_eq!(input(&inputs, "release"), "quiet-lagoon");

        let ctx = context(&repo, &github, &cargo);
        repo.git(&["checkout", RELEASE_BRANCH]);
        RcBuildCmd {
            branch: None,
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci rc-build failed");
        let rc_sha = repo.git(&["rev-parse", &format!("origin/{RC_BRANCH}")]);
        repo.git(&["checkout", "--detach", &rc_sha]);
        RcTagCmd {
            branch: Some(RC_BRANCH.to_string()),
            commit: rc_sha.clone(),
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci rc-tag failed");
        assert_eq!(
            tagged_commit_on_origin(&repo, &(names.tag)(names.first_rc)),
            rc_sha
        );

        // The prep PR is squash-merged into the release branch.
        repo.git(&["checkout", RELEASE_BRANCH]);
        repo.git(&["pull", "origin", RELEASE_BRANCH]);
        repo.squash_merge(PREP_BRANCH, "release: core v0.2.0 (#5)");
        repo.git(&["push", "origin", RELEASE_BRANCH]);

        // `release ship` dispatches release-ship.yml once the prep PR has merged.
        let github = FakeGithubOps::new().with_pr_state_for_head(
            PREP_BRANCH,
            PrState {
                number: 5,
                state: "MERGED".to_string(),
                merged_at: Some("2026-10-15T00:00:00Z".to_string()),
            },
        );
        ShipCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run_non_interactive(&context(&repo, &github, &cargo))
        .expect("release ship failed");
        let (workflow, inputs) = dispatched(&github);
        assert_eq!(workflow, "release-ship.yml");
        assert_eq!(input(&inputs, "release"), "quiet-lagoon");

        // release-ship.yml: tag, publish, create GitHub releases, then merge back.
        let github = FakeGithubOps::new();
        let ctx = context(&repo, &github, &cargo);
        TagCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            push: true,
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci tag failed");
        CratesPublishCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci crates-publish failed");
        GithubReleaseCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci github-release failed");
        MergeBackCmd {
            branch: Some(RELEASE_BRANCH.to_string()),
            dry_run: false,
        }
        .run(&ctx)
        .expect("release ci merge-back failed");

        assert_eq!(
            tagged_commit_on_origin(&repo, &(names.tag)("0.2.0")),
            repo.git(&["rev-parse", &format!("origin/{RELEASE_BRANCH}")])
        );
        assert_eq!(cargo.published_crates_io(), ["core"]);
        assert_eq!(
            github
                .created_releases()
                .into_iter()
                .map(|(tag, ..)| tag)
                .collect::<Vec<_>>(),
            [(names.tag)("0.2.0")]
        );
        let merge_back = github.created_prs();
        assert_eq!(
            (merge_back[0].0.as_str(), merge_back[0].1.as_str()),
            (names.trunk, "reconcile/quiet-lagoon")
        );
        assert!(on_origin(&repo, "refs/heads/reconcile/quiet-lagoon"));
    }
}
