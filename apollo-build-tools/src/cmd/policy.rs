//! Repository rules commands

mod apply;

use crate::policy::{self, Api, Outcome, Report, RepositoryFile};
use crate::services::Context;
use apply::ApplyCmd;
use clap::{Args, Subcommand};
use miette::Result;

#[derive(Subcommand)]
pub(crate) enum PolicyCommands {
    /// Compare the rules in .build-tools/config.toml with the repository's live GitHub rules
    ///
    /// Exits 0 when they match, 1 on an error or an item the token can't read,
    /// and 2 on drift.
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

    /// Report drift in what the token can read, and list the rest as unverified
    #[arg(long)]
    partial_ok: bool,
}

/// The repository `policy` commands act on.
fn repo(ctx: &Context) -> &str {
    // gh fills in {owner}/{repo} from the checkout's remote.
    ctx.github_repo.as_deref().unwrap_or("{owner}/{repo}")
}

impl CheckCmd {
    fn run(&self, ctx: &Context) -> Result<i32> {
        let file = RepositoryFile::load(ctx.workspace_root(), ctx.fs.as_ref())?;
        let report = policy::check(&file, &Api::new(ctx.github.as_ref(), repo(ctx)))?;

        if self.json {
            println!("{:#}", report.to_json());
        } else {
            print!("{report}");
        }
        let code = exit_code(&report, self.partial_ok);
        if code == 1 {
            eprintln!(
                "Some items couldn't be read. Grant the permissions listed, or pass --partial-ok."
            );
        }
        Ok(code)
    }
}

/// An unreadable item fails the check unless `partial_ok`, so it never passes as clean.
fn exit_code(report: &Report, partial_ok: bool) -> i32 {
    if !report.unverified.is_empty() && !partial_ok {
        return 1;
    }
    match report.outcome() {
        Outcome::Drift => 2,
        Outcome::Clean | Outcome::Partial => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::{CheckCmd, PolicyCommands};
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
    "#};

    /// A repository whose settings are `settings` and whose release bot variable matches `FILE`.
    fn repository(settings: Value) -> FakeGithubOps {
        FakeGithubOps::new()
            .with_api_response("repos/acme/widgets", settings)
            .with_api_response(
                "repos/acme/widgets/actions/variables/RELEASE_BOT_LOGIN",
                json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
            )
            .with_api_response("repos/acme/widgets/rulesets?per_page=100", json!([]))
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

    /// Run `policy check` against `github` and return its exit code.
    fn exit_code(github: FakeGithubOps, json: bool, partial_ok: bool) -> i32 {
        let fs = FakeFileOps::with_files([("/test/workspace/.build-tools/config.toml", FILE)]);
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            github,
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
        .with_github_repo("acme/widgets");
        PolicyCommands::Check(CheckCmd { json, partial_ok })
            .run(&ctx)
            .unwrap()
    }

    #[test]
    fn matching_repository_exits_0_as_text_or_json() {
        assert_eq!(exit_code(repository(matching_settings()), false, false), 0);
        assert_eq!(exit_code(repository(matching_settings()), true, false), 0);
    }

    #[test]
    fn drift_exits_2_even_with_partial_ok() {
        let drifted = json!({
            "default_branch": "main",
            "allow_merge_commit": true,
            "squash_merge_commit_title": "PR_TITLE",
        });
        assert_eq!(exit_code(repository(drifted.clone()), false, false), 2);
        assert_eq!(exit_code(repository(drifted), false, true), 2);
    }

    #[test]
    fn unreadable_items_exit_1_unless_partial_is_accepted() {
        let hidden = json!({ "default_branch": "main" });
        assert_eq!(exit_code(repository(hidden.clone()), false, false), 1);
        assert_eq!(exit_code(repository(hidden), false, true), 0);
    }
}
