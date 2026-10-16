//! Merge the merge-back PR once the trunk's required checks pass on the release app's commit
//!
//! The release app may skip review on the trunk, so it merges only the exact commit
//! it pushed. `release ci merge-back` records that commit with a `Release: merge-back`
//! check run, which only the app that created it can change. `land` merges the PR
//! only while its head carries that record, and pins the merge to that head, so a
//! commit anyone else pushes leaves the PR for normal review.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::policy::{Api, Read};
use crate::services::{ApiResponse, Context, WriteMethod};
use crate::support::config::{CONFIG_FILE, read_release_app};
use crate::support::refusal::Refusal;
use crate::support::release_settings::{ReleaseSettings, github_repository};
use clap::Args;
use miette::{Result, miette};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// The check run that marks the commit the release app pushed to the merge-back branch.
const MERGE_BACK_CHECK: &str = "Release: merge-back";

/// Merge the merge-back PR once its required checks pass (CI only)
///
/// Merges only when the PR's head is the commit `release ci merge-back` pushed and
/// recorded, and every check the trunk's rulesets require has succeeded on it.
/// Exits 2 when a required check failed or the PR conflicts with the trunk.
#[derive(Args)]
pub(crate) struct LandCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    pub branch: String,
}

/// An open merge-back PR.
struct MergeBackPr {
    number: u64,
    title: String,
    head: String,
    conflicted: bool,
}

/// Why the release app isn't merging an open merge-back PR yet.
#[derive(Debug, PartialEq)]
enum WaitingOn {
    /// Required checks are still running on the release app's commit.
    Checks,
    /// These required checks failed on the release app's commit.
    ChecksFailed(Vec<String>),
    /// The PR conflicts with the trunk.
    Conflict,
    /// Its head isn't the release app's commit, so a person reviews and merges it.
    Review,
}

impl WaitingOn {
    /// What the PR is waiting on and what a maintainer does next.
    fn next(&self, pr: u64, branch: &str, trunk: &str) -> String {
        match self {
            Self::Checks => format!(
                "Merge-back PR #{pr} is waiting on checks; the release app merges it when they pass."
            ),
            Self::ChecksFailed(checks) => format!(
                "Required check {} failed on the release app's commit to PR #{pr}. Fix the cause on {trunk}, then close the PR and re-run the ship workflow's Merge Back job. Or push a fix to {branch}; the PR then needs normal review.",
                checks.join(", ")
            ),
            Self::Conflict => format!(
                "Merge-back PR #{pr} conflicts with {trunk}. Resolve it on {branch} and get the PR reviewed."
            ),
            Self::Review => format!(
                "Merge-back PR #{pr} has commits the release app didn't push: review and merge it."
            ),
        }
    }
}

impl LandCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let info = ReleaseBranchInfo::parse(&self.branch)
            .ok_or_else(|| miette!("Invalid release branch name: {}", self.branch))?;
        let trunk = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
            .branches
            .trunk;
        let release_app = read_release_app(ctx.workspace_root(), &*ctx.fs)?.ok_or_else(|| {
            miette!("Set actors.release-app.bypass.app in {CONFIG_FILE}, so land can tell the release app's commits apart.")
        })?;
        let repository = github_repository(ctx)?;
        let api = Api::new(&*ctx.github, &repository);
        let branch = info.reconcile_branch_name();

        let Some(pr) = open_pr(&api, &repository, &branch, &trunk)? else {
            println!("No open merge-back PR from {branch}.");
            return Ok(());
        };
        match waiting_on(&api, &pr, &trunk, &release_app)? {
            None => merge(ctx, &repository, &pr),
            Some(waiting @ WaitingOn::ChecksFailed(_)) => Err(Refusal::new(
                "checks_failed",
                waiting.next(pr.number, &branch, &trunk),
                "The PR stays open until a maintainer acts.",
            )
            .into()),
            Some(WaitingOn::Conflict) => Err(Refusal::new(
                "merge_back_conflicted",
                WaitingOn::Conflict.next(pr.number, &branch, &trunk),
                "The PR stays open until a maintainer acts.",
            )
            .into()),
            Some(waiting) => {
                println!("{}", waiting.next(pr.number, &branch, &trunk));
                Ok(())
            }
        }
    }
}

/// What the PR waits on, or `None` when the release app can merge it now.
fn waiting_on(
    api: &Api,
    pr: &MergeBackPr,
    trunk: &str,
    release_app: &str,
) -> Result<Option<WaitingOn>> {
    if !recorded_by(api, &pr.head, release_app)? {
        return Ok(Some(WaitingOn::Review));
    }
    // GitHub runs no PR checks while the PR conflicts, so they would never finish.
    if pr.conflicted {
        return Ok(Some(WaitingOn::Conflict));
    }
    let required = required_checks(api, trunk)?;
    let runs = read(
        api,
        &format!("/commits/{}/check-runs?per_page=100", pr.head),
    )?;
    let statuses = read(api, &format!("/commits/{}/status", pr.head))?;
    let (failed, pending) = check_states(&required, &runs, &statuses);
    Ok(if !failed.is_empty() {
        Some(WaitingOn::ChecksFailed(failed))
    } else if pending {
        Some(WaitingOn::Checks)
    } else {
        None
    })
}

/// The open PR from `branch` into `trunk`, if there is one.
fn open_pr(api: &Api, repository: &str, branch: &str, trunk: &str) -> Result<Option<MergeBackPr>> {
    let owner = repository.split('/').next().unwrap_or_default();
    let open = read(
        api,
        &format!("/pulls?head={owner}:{branch}&base={trunk}&state=open&per_page=1"),
    )?;
    let Some(number) = open.get(0).and_then(|pr| pr["number"].as_u64()) else {
        return Ok(None);
    };
    // Only a single PR's own read reports whether it conflicts.
    let pr = read(api, &format!("/pulls/{number}"))?;
    Ok(Some(MergeBackPr {
        number,
        title: pr["title"].as_str().unwrap_or_default().to_string(),
        head: pr["head"]["sha"].as_str().unwrap_or_default().to_string(),
        conflicted: pr["mergeable_state"] == "dirty",
    }))
}

/// Whether `release_app` recorded `sha` as the merge-back commit it pushed.
fn recorded_by(api: &Api, sha: &str, release_app: &str) -> Result<bool> {
    let runs = read(
        api,
        &format!("/commits/{sha}/check-runs?check_name=Release:%20merge-back"),
    )?;
    Ok(runs["check_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|run| {
            run["name"] == MERGE_BACK_CHECK
                && run["app"]["slug"] == release_app
                && run["conclusion"] == "success"
        }))
}

/// The check names the trunk's rulesets require.
fn required_checks(api: &Api, trunk: &str) -> Result<BTreeSet<String>> {
    let rules = read(api, &format!("/rules/branches/{trunk}"))?;
    Ok(rules
        .as_array()
        .into_iter()
        .flatten()
        .filter(|rule| rule["type"] == "required_status_checks")
        .flat_map(|rule| {
            rule["parameters"]["required_status_checks"]
                .as_array()
                .into_iter()
                .flatten()
        })
        .filter_map(|check| check["context"].as_str().map(String::from))
        .collect())
}

/// The required checks that failed, and whether any is still missing or running,
/// given a commit's latest check runs and its combined commit status.
fn check_states(
    required: &BTreeSet<String>,
    runs: &Value,
    statuses: &Value,
) -> (Vec<String>, bool) {
    let mut failed = Vec::new();
    let mut pending = false;
    for name in required {
        let run = runs["check_runs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|run| run["name"] == name.as_str());
        let status = statuses["statuses"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|status| status["context"] == name.as_str());
        let outcome = match (run, status) {
            (Some(run), _) if run["status"] != "completed" => None,
            (Some(run), _) => Some(matches!(
                run["conclusion"].as_str(),
                Some("success" | "neutral" | "skipped")
            )),
            (None, Some(status)) => match status["state"].as_str() {
                Some("success") => Some(true),
                Some("failure" | "error") => Some(false),
                _ => None,
            },
            (None, None) => None,
        };
        match outcome {
            Some(true) => {}
            Some(false) => failed.push(name.clone()),
            None => pending = true,
        }
    }
    (failed, pending)
}

/// Squash-merge `pr` with its title, only while its head is still the commit checked.
fn merge(ctx: &Context, repository: &str, pr: &MergeBackPr) -> Result<()> {
    let body = json!({
        "merge_method": "squash",
        "sha": pr.head,
        "commit_title": format!("{} (#{})", pr.title, pr.number),
    });
    let path = format!("repos/{repository}/pulls/{}/merge", pr.number);
    match ctx.github.api_write(WriteMethod::Put, &path, Some(&body))? {
        ApiResponse::Found(_) => {
            println!("Merged merge-back PR #{}.", pr.number);
            Ok(())
        }
        // The head moved after it was checked; the run for the new head decides.
        ApiResponse::Status { status: 409, .. } => {
            println!(
                "Merge-back PR #{} changed while it was checked, so it wasn't merged.",
                pr.number
            );
            Ok(())
        }
        ApiResponse::Status { status, message } => Err(miette!(
            "GitHub refused to merge merge-back PR #{} (HTTP {status}): {message}",
            pr.number
        )),
    }
}

/// Whether the release app recorded `sha` as a merge-back commit it pushed. `false`
/// when `actors.release-app.bypass.app` isn't set, since nothing can be vouched for.
///
/// # Errors
///
/// When the settings or GitHub can't be read.
pub(super) fn is_recorded(ctx: &Context, sha: &str) -> Result<bool> {
    let Some(release_app) = read_release_app(ctx.workspace_root(), &*ctx.fs)? else {
        return Ok(false);
    };
    let repository = github_repository(ctx)?;
    recorded_by(&Api::new(&*ctx.github, &repository), sha, &release_app)
}

/// Mark `sha` as the commit the release app pushed to the merge-back branch, so
/// `land` merges the PR while its head is that commit.
///
/// # Errors
///
/// When GitHub refuses the check run, such as for a token without Checks: write.
pub(super) fn record_commit(ctx: &Context, sha: &str) -> Result<()> {
    let repository = github_repository(ctx)?;
    let body = json!({
        "name": MERGE_BACK_CHECK,
        "head_sha": sha,
        "status": "completed",
        "conclusion": "success",
        "output": {
            "title": "Pushed by the release app",
            "summary": "The release app merges this PR once the trunk's required checks pass on this commit.",
        },
    });
    let path = format!("repos/{repository}/check-runs");
    match ctx
        .github
        .api_write(WriteMethod::Post, &path, Some(&body))?
    {
        ApiResponse::Found(_) => Ok(()),
        ApiResponse::Status { status, message } => Err(miette!(
            help = "The release app's token needs Checks: write.",
            "GitHub answered HTTP {status} recording the merge-back commit: {message}"
        )),
    }
}

/// Read a path under the repository, failing when it's missing or forbidden.
fn read(api: &Api, path: &str) -> Result<Value> {
    match api.repo(path)? {
        Read::Found(body) => Ok(body),
        Read::NotFound | Read::Forbidden => Err(miette!(
            "Can't read {path}. The release app's token needs Pull requests, Checks, Commit statuses and Administration: read."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    const RECORDED: &str = "recorded-head";
    const MERGE: &str = "repos/test/repo/pulls/7/merge";
    const CONFIG: &str = r#"
        version = 1
        [actors.release-app]
        login = "apollo-marvin[bot]"
        bypass = { app = "apollo-marvin", id = 1 }
    "#;

    /// Merge-back PR #7 with `head`, of which only [`RECORDED`] carries the release
    /// app's record. The trunk requires `Test (linux)` and `codecov/patch`, and `head`
    /// has these check runs and commit statuses.
    fn merge_back_pr(head: &str, runs: Value, statuses: Value) -> FakeGithubOps {
        let repo = "repos/test/repo";
        let recorded = if head == RECORDED {
            json!([{ "name": MERGE_BACK_CHECK, "app": { "slug": "apollo-marvin" }, "conclusion": "success" }])
        } else {
            json!([])
        };
        FakeGithubOps::new()
            .with_api_response(
                format!(
                    "{repo}/pulls?head=test:reconcile/quiet-lagoon&base=main&state=open&per_page=1"
                ),
                json!([{ "number": 7 }]),
            )
            .with_api_response(
                format!("{repo}/pulls/7"),
                json!({
                    "title": "chore(reconcile): core v0.2.0 release",
                    "head": { "sha": head },
                    "mergeable_state": "clean",
                }),
            )
            .with_api_response(
                format!("{repo}/commits/{head}/check-runs?check_name=Release:%20merge-back"),
                json!({ "check_runs": recorded }),
            )
            .with_api_response(
                format!("{repo}/rules/branches/main"),
                json!([{
                    "type": "required_status_checks",
                    "parameters": { "required_status_checks": [
                        { "context": "Test (linux)" },
                        { "context": "codecov/patch" },
                    ]},
                }]),
            )
            .with_api_response(
                format!("{repo}/commits/{head}/check-runs?per_page=100"),
                json!({ "check_runs": runs }),
            )
            .with_api_response(
                format!("{repo}/commits/{head}/status"),
                json!({ "statuses": statuses }),
            )
    }

    fn test_linux(conclusion: &str) -> Value {
        json!([{ "name": "Test (linux)", "status": "completed", "conclusion": conclusion }])
    }

    fn codecov(state: &str) -> Value {
        json!([{ "context": "codecov/patch", "state": state }])
    }

    fn land(github: FakeGithubOps) -> Result<()> {
        let ctx = Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            github,
            FakeFileOps::with_files([("/test/workspace/.build-tools/config.toml", CONFIG)]),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        );
        LandCmd {
            branch: "release/quiet-lagoon".to_string(),
        }
        .run(&ctx)
    }

    fn refusal_code(error: &miette::Report) -> &'static str {
        error.downcast_ref::<Refusal>().expect("a refusal").code()
    }

    #[test]
    fn merges_the_recorded_commit_once_required_checks_pass() {
        let github = merge_back_pr(RECORDED, test_linux("success"), codecov("success"));
        let github_ref = github.clone();

        land(github).unwrap();

        assert_eq!(
            github_ref.api_writes(),
            [(
                WriteMethod::Put,
                MERGE.to_string(),
                Some(json!({
                    "merge_method": "squash",
                    "sha": RECORDED,
                    "commit_title": "chore(reconcile): core v0.2.0 release (#7)",
                })),
            )]
        );
    }

    #[test]
    fn leaves_a_pr_a_maintainer_pushed_to_for_review() {
        let github = merge_back_pr("maintainer-head", test_linux("success"), codecov("success"));
        let github_ref = github.clone();

        land(github).unwrap();

        assert!(github_ref.api_writes().is_empty());
    }

    #[test]
    fn merges_nothing_when_the_head_moves_after_the_check() {
        let github = merge_back_pr(RECORDED, test_linux("success"), codecov("success"))
            .with_api_write_error(WriteMethod::Put, MERGE, 409, "Head branch was modified");

        land(github).unwrap();
    }

    #[test]
    fn a_failed_required_check_is_named_and_exits_2() {
        let github = merge_back_pr(RECORDED, test_linux("failure"), codecov("success"));
        let github_ref = github.clone();

        let error = land(github).unwrap_err();

        assert_eq!(refusal_code(&error), "checks_failed");
        assert!(
            error.to_string().starts_with(
                "Required check Test (linux) failed on the release app's commit to PR #7."
            ),
            "{error}"
        );
        assert!(github_ref.api_writes().is_empty());
    }

    #[test]
    fn a_conflict_with_the_trunk_exits_2() {
        let github = merge_back_pr(RECORDED, test_linux("success"), codecov("success"))
            .with_api_response(
                "repos/test/repo/pulls/7",
                json!({ "title": "t", "head": { "sha": RECORDED }, "mergeable_state": "dirty" }),
            );

        let error = land(github).unwrap_err();

        assert_eq!(refusal_code(&error), "merge_back_conflicted");
        assert!(error.to_string().contains("conflicts with main"));
    }

    #[test]
    fn waits_while_a_required_check_is_running() {
        let github = merge_back_pr(RECORDED, test_linux("success"), codecov("pending"));
        let github_ref = github.clone();

        land(github).unwrap();

        assert!(github_ref.api_writes().is_empty());
    }
}
