//! Repository rules commands

mod apply;

use crate::policy::{self, Api, Outcome, Report, RepositoryFile, repo};
use crate::services::Context;
use crate::support::ci;
use apply::ApplyCmd;
use clap::{Args, Subcommand};
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum PolicyCommands {
    /// Compare the rules in .build-tools/config.toml with the repository's live GitHub rules
    ///
    /// Exits 0 when they match, 1 on an error, and 2 on drift. Items the token
    /// can't read are listed as warnings and don't change the exit code.
    Check(CheckCmd),
    /// Change the repository's live GitHub rules to match .build-tools/config.toml
    ///
    /// Prints the changes, asks for confirmation, then makes them with your gh
    /// login, which needs Administration: write. Exits 0 when the changes were
    /// made, there was nothing to change, or after --dry-run; 1 on an error, an
    /// item that can't be read, a refusal, or when you decline.
    Apply(ApplyCmd),
}

impl PolicyCommands {
    /// Run the command and return the process exit code it calls for.
    pub(crate) fn run(&self, ctx: &Context) -> Result<i32> {
        match self {
            Self::Check(cmd) => cmd.run(ctx),
            Self::Apply(cmd) => cmd.run(ctx),
        }
    }
}

#[derive(Args)]
pub(crate) struct CheckCmd {
    /// Print the result as JSON
    #[arg(long)]
    json: bool,
}

impl CheckCmd {
    fn run(&self, ctx: &Context) -> Result<i32> {
        let file = RepositoryFile::load(ctx.workspace_root(), ctx.fs.as_ref())?;
        let report = policy::check(&file, &Api::new(ctx.github.as_ref(), repo(ctx)))?;

        if self.json {
            println!("{:#}", report.to_json());
        } else {
            print!("{report}");
            for warning in warnings(&report) {
                ci::warning(&ctx.ci, &warning);
            }
        }
        Ok(match report.outcome() {
            Outcome::Drift => 2,
            Outcome::Clean | Outcome::Partial => 0,
        })
    }
}

/// One CI warning for each drifted item, then one for each unverified item, so
/// a run that passes on drift still names what differs.
fn warnings(report: &Report) -> Vec<String> {
    let drift = report.items.iter().map(ToString::to_string);
    let unverified = report
        .unverified
        .iter()
        .map(|item| format!("unverified: {item}"));
    drift.chain(unverified).collect()
}

#[cfg(test)]
mod tests {
    use super::{CheckCmd, PolicyCommands, warnings};
    use crate::policy::{self, Api, RepositoryFile, repo};
    use crate::services::{
        Context, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps,
        FakeSemverOps,
    };
    use indoc::indoc;
    use serde_json::{Value, json};

    const FILE: &str = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false
        squash_merge_commit_title = "PR_TITLE"

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [actors.admins]
        bypass = { role = "admin" }

        [policy.variables]
        RELEASE_BOT_LOGIN = { actor = "release-app" }

        [[policy.ruleset]]
        name = "release branches"
        branches = ["release/*"]
        block_deletion = true
        bypass = [{ actor = "admins", mode = "pull_request" }]
    "#};

    /// A repository whose settings are `settings`, whose `RELEASE_BOT_LOGIN`
    /// matches `FILE`, and whose "release branches" ruleset matches it but
    /// hides its one bypass entry from the release app's token.
    fn repository(settings: Value) -> FakeGithubOps {
        FakeGithubOps::new()
            .with_api_response("repos/acme/widgets", settings)
            .with_api_response(
                "repos/acme/widgets/actions/variables/RELEASE_BOT_LOGIN",
                json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
            )
            .with_api_response(
                "repos/acme/widgets/rulesets?per_page=100",
                json!([{ "id": 1, "name": "release branches", "source_type": "Repository" }]),
            )
            .with_api_response(
                "repos/acme/widgets/rulesets/1",
                json!({
                    "id": 1,
                    "name": "release branches",
                    "target": "branch",
                    "enforcement": "active",
                    "conditions": { "ref_name": { "include": ["refs/heads/release/*"], "exclude": [] } },
                    "rules": [{ "type": "deletion" }],
                    "current_user_can_bypass": "never",
                }),
            )
            .with_graphql_response(
                "Viewer",
                json!({ "viewer": { "login": "apollo-marvin[bot]" } }),
            )
            .with_graphql_response(
                "RulesetBypassCounts",
                json!({
                    "repository": { "rulesets": { "nodes": [
                        { "name": "release branches", "bypassActors": { "totalCount": 1 } },
                    ] } },
                }),
            )
            .with_api_response(
                "repos/acme/widgets/branches?protected=true&per_page=100",
                json!([]),
            )
            .with_api_response("repos/acme/widgets/pulls?state=all&per_page=100", json!([]))
    }

    fn matching_settings() -> Value {
        json!({
            "default_branch": "main",
            "allow_merge_commit": false,
            "squash_merge_commit_title": "PR_TITLE",
        })
    }

    fn drifted_settings() -> Value {
        json!({
            "default_branch": "main",
            "allow_merge_commit": true,
            "squash_merge_commit_title": "PR_TITLE",
        })
    }

    /// A repository where, besides the hidden bypass entry, the variable can't be read.
    fn unreadable_variable(settings: Value) -> FakeGithubOps {
        repository(settings).with_api_status(
            "repos/acme/widgets/actions/variables/RELEASE_BOT_LOGIN",
            403,
        )
    }

    /// A context whose workspace holds `FILE` and whose repository is `github`.
    fn context(github: FakeGithubOps) -> Context {
        let fs = FakeFileOps::with_files([("/test/workspace/.build-tools/config.toml", FILE)]);
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            github,
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
        .with_github_repo("acme/widgets")
    }

    /// Run `policy check` against `github` and return its exit code.
    fn exit_code(github: FakeGithubOps, json: bool) -> i32 {
        PolicyCommands::Check(CheckCmd { json })
            .run(&context(github))
            .unwrap()
    }

    /// The CI warnings `policy check` prints for `github`.
    fn ci_warnings(github: FakeGithubOps) -> Vec<String> {
        let ctx = context(github);
        let file = RepositoryFile::load(ctx.workspace_root(), ctx.fs.as_ref()).unwrap();
        let report = policy::check(&file, &Api::new(ctx.github.as_ref(), repo(&ctx))).unwrap();
        warnings(&report)
    }

    #[test]
    fn hidden_bypass_entries_are_warnings_that_exit_0_as_text_or_json() {
        assert_eq!(exit_code(repository(matching_settings()), false), 0);
        assert_eq!(exit_code(repository(matching_settings()), true), 0);
    }

    #[test]
    fn other_unverified_items_are_warnings_that_exit_0() {
        assert_eq!(
            exit_code(unreadable_variable(matching_settings()), false),
            0
        );
    }

    #[test]
    fn drift_exits_2_alongside_unverified_items() {
        assert_eq!(exit_code(unreadable_variable(drifted_settings()), false), 2);
    }

    #[test]
    fn each_drifted_item_is_a_warning_that_exits_2() {
        let settings = || {
            json!({
                "default_branch": "main",
                "allow_merge_commit": true,
                "squash_merge_commit_title": "COMMIT_OR_PR_TITLE",
            })
        };
        assert_eq!(
            ci_warnings(unreadable_variable(settings())),
            [
                "drift (critical): setting allow_merge_commit: expected false, actual true",
                "drift (critical): setting squash_merge_commit_title: expected \"PR_TITLE\", actual \"COMMIT_OR_PR_TITLE\"",
                "unverified: ruleset \"release branches\" bypass entry admins (pull_request) (not checked: GitHub shows bypass entries only to callers with Administration: write)",
                "unverified: variable RELEASE_BOT_LOGIN (needs Variables: read)",
            ]
        );
        assert_eq!(exit_code(unreadable_variable(settings()), false), 2);
    }
}
