use super::{ApplyCmd, Confirm};
use crate::policy::{self, Api, Plan, RepositoryFile};
use crate::services::{
    Context, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    WriteMethod,
};
use indoc::indoc;
use miette::Result;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::BTreeMap;

const FILE: &str = indoc! {r#"
    version = 1

    [actors.release-app]
    login = "apollo-marvin[bot]"
    bypass = { app = "apollo-marvin", id = 100 }

    [policy.settings]
    allow_merge_commit = false
    squash_merge_commit_message = "COMMIT_MESSAGES"

    [policy.checks.actions]
    app = "github-actions"
    names = ["Test (linux)"]

    [[policy.ruleset]]
    name = "trunk: merge gate"
    branches = ["~DEFAULT_BRANCH"]
    merge_methods = ["squash"]
    required_checks = "actions"
    block_force_push = true

    [[policy.ruleset]]
    name = "release branches"
    branches = ["release/*"]
    exclude = ["release/*-prep"]
    merge_methods = ["squash"]
    required_approvals = 1
    bypass = [{ actor = "release-app", mode = "always" }]
"#};

const REPO: &str = "repos/acme/widgets";
const GITHUB_ACTIONS_ID: u64 = 15368;

fn path(suffix: &str) -> String {
    format!("{REPO}{suffix}")
}

/// The repository's settings and rulesets as GitHub serves them, changed by
/// the writes `policy apply` sends as GitHub would change them.
struct Live {
    settings: Value,
    rulesets: BTreeMap<u64, Value>,
}

impl Live {
    /// A repository whose squash commit message, "release branches" exclude
    /// and bypass list differ from `FILE`, that lacks "trunk: merge gate", and
    /// that has an undeclared ruleset requiring checks on the trunk.
    fn drifted() -> Self {
        let release_branches = json!({
            "name": "release branches",
            "target": "branch",
            "enforcement": "active",
            "conditions": { "ref_name": {
                "include": ["refs/heads/release/*"],
                "exclude": ["refs/heads/release/**-final"],
            } },
            "rules": [{ "type": "pull_request", "parameters": {
                "required_approving_review_count": 1,
                "dismiss_stale_reviews_on_push": false,
                "allowed_merge_methods": ["squash"],
            } }],
            "bypass_actors": [
                { "actor_id": 100, "actor_type": "Integration", "bypass_mode": "always" },
                { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" },
            ],
        });
        let old_checks = json!({
            "name": "Required status checks",
            "target": "branch",
            "enforcement": "active",
            "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
            "rules": [{ "type": "required_status_checks", "parameters": {
                "required_status_checks": [
                    { "context": "Test (rust-8c)", "integration_id": GITHUB_ACTIONS_ID },
                ],
            } }],
            "bypass_actors": [],
        });
        Self {
            settings: json!({
                "default_branch": "main",
                "allow_merge_commit": false,
                "squash_merge_commit_title": "PR_TITLE",
                "squash_merge_commit_message": "BLANK",
            }),
            rulesets: BTreeMap::from([(1, release_branches), (2, old_checks)]),
        }
    }

    fn serve(&self, github: &FakeGithubOps) {
        let list: Vec<Value> = self
            .rulesets
            .iter()
            .map(|(id, ruleset)| {
                json!({ "id": id, "name": ruleset["name"], "source_type": "Repository" })
            })
            .collect();
        let mut github = github
            .clone()
            .with_api_response(REPO, self.settings.clone())
            .with_api_response(path("/rulesets?per_page=100"), json!(list));
        for (id, ruleset) in &self.rulesets {
            let mut detail = ruleset.clone();
            detail["id"] = json!(id);
            github = github.with_api_response(path(&format!("/rulesets/{id}")), detail);
        }
    }

    fn write(&mut self, method: WriteMethod, path: &str, body: Option<&Value>) {
        let body = body.cloned().unwrap_or_default();
        match (method, path.strip_prefix(REPO).unwrap()) {
            (WriteMethod::Patch, "") => {
                for (key, value) in body.as_object().unwrap() {
                    self.settings[key] = value.clone();
                }
            }
            (method, path) => panic!("unexpected write: {method:?} {path}"),
        }
    }
}

/// A fake GitHub serving `live`, which each write changes.
fn github(live: Live) -> FakeGithubOps {
    let github = FakeGithubOps::new()
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(
            path("/actions/variables/RELEASE_BOT_LOGIN"),
            json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
        )
        .with_api_response(path("/pulls?state=all&per_page=100"), json!([]));
    live.serve(&github);
    let live = RefCell::new(live);
    github.on_api_write(move |github, method, path, body| {
        let mut live = live.borrow_mut();
        live.write(method, path, body);
        live.serve(github);
    })
}

fn context(github: &FakeGithubOps) -> Context {
    let fs = FakeFileOps::with_files([("/test/workspace/.build-tools/config.toml", FILE)]);
    Context::test_with_all_fakes(
        FakeGitOps::new(),
        FakeCargoOps::new(),
        github.clone(),
        fs,
        FakeMetadataOps::new(),
        FakeSemverOps::new(),
    )
    .with_github_repo("acme/widgets")
}

fn cmd(yes: bool) -> ApplyCmd {
    ApplyCmd {
        dry_run: false,
        yes,
    }
}

fn run(github: &FakeGithubOps, cmd: &ApplyCmd, confirm: Option<Confirm>) -> Result<i32> {
    cmd.apply(&context(github), confirm)
}

/// The method and path of each write sent so far.
fn writes(github: &FakeGithubOps) -> Vec<(WriteMethod, String)> {
    github
        .api_writes()
        .into_iter()
        .map(|(method, path, _)| (method, path))
        .collect()
}

fn plan(github: &FakeGithubOps) -> String {
    let file = RepositoryFile::parse(FILE).unwrap();
    let api = Api::new(github, "acme/widgets");
    let report = policy::check(&file, &api).unwrap();
    Plan::new(report, &api).unwrap().to_string()
}

#[test]
fn apply_makes_the_settings_match_and_a_second_run_changes_nothing() {
    let github = github(Live::drifted());

    assert_eq!(run(&github, &cmd(true), None).unwrap(), 0);
    assert_eq!(writes(&github), [(WriteMethod::Patch, REPO.to_string())]);
    assert_eq!(
        github.api_writes()[0].2,
        Some(json!({
            "squash_merge_commit_title": "PR_TITLE",
            "squash_merge_commit_message": "COMMIT_MESSAGES",
        }))
    );

    assert_eq!(run(&github, &cmd(true), None).unwrap(), 0);
    assert_eq!(writes(&github).len(), 1);
}

#[test]
fn plan_lists_the_changes_then_what_to_fix_by_hand() {
    let github = github(Live::drifted());

    let plan = plan(&github);
    assert!(
        plan.starts_with(indoc! {r#"
            Changes:
              update settings: squash_merge_commit_message from "BLANK" to "COMMIT_MESSAGES", resending squash_merge_commit_title as "PR_TITLE" because GitHub requires it
            To fix by hand, because policy apply doesn't change them:
              drift (critical): ruleset "trunk: merge gate"
        "#}),
        "{plan}"
    );
}

#[test]
fn dry_run_writes_nothing() {
    let github = github(Live::drifted());
    let dry_run = ApplyCmd {
        dry_run: true,
        yes: false,
    };

    assert_eq!(run(&github, &dry_run, None).unwrap(), 0);
    assert!(writes(&github).is_empty());
}

#[test]
fn without_a_terminal_it_refuses_unless_yes_is_passed() {
    let github = github(Live::drifted());

    let error = run(&github, &cmd(false), None).unwrap_err();
    assert!(error.to_string().contains("Pass --yes"), "{error}");
    assert!(writes(&github).is_empty());
}

#[test]
fn it_writes_only_once_confirmed() {
    let github = github(Live::drifted());

    assert_eq!(run(&github, &cmd(false), Some(&|| Ok(false))).unwrap(), 1);
    assert!(writes(&github).is_empty());

    assert_eq!(run(&github, &cmd(false), Some(&|| Ok(true))).unwrap(), 0);
    assert!(!writes(&github).is_empty());
}

#[test]
fn it_refuses_to_run_in_ci() {
    let github = github(Live::drifted());
    let mut ctx = context(&github);
    ctx.ci.enabled = true;

    let error = cmd(true).apply(&ctx, None).unwrap_err();
    assert!(error.to_string().contains("doesn't run in CI"), "{error}");
    assert!(writes(&github).is_empty());
}

#[test]
fn it_refuses_to_write_while_anything_is_unverified() {
    let github =
        github(Live::drifted()).with_api_status(path("/actions/variables/RELEASE_BOT_LOGIN"), 403);

    let error = run(&github, &cmd(true), None).unwrap_err();
    assert!(error.to_string().contains("couldn't be read"), "{error}");
    assert!(writes(&github).is_empty());
}

#[test]
fn variable_and_classic_protection_are_left_for_an_admin() {
    let github = github(Live::drifted())
        .with_api_status(path("/actions/variables/RELEASE_BOT_LOGIN"), 404)
        .with_api_response(
            path("/branches?protected=true&per_page=100"),
            json!([{ "name": "main" }]),
        )
        .with_api_response(path("/branches/main/protection"), json!({}));

    run(&github, &cmd(true), None).unwrap();
    assert!(
        writes(&github)
            .iter()
            .all(|(_, path)| !path.contains("variables") && !path.contains("protection"))
    );
    let plan = plan(&github);
    assert!(
        plan.contains(concat!(
            "  drift: classic_protection main\n",
            "    expected: \"none: rulesets only\"\n",
            "    actual:   \"classic branch protection\"\n",
            "  drift: variable RELEASE_BOT_LOGIN\n",
            "    expected: \"apollo-marvin[bot]\"\n",
            "    actual:   not set\n",
        )),
        "{plan}"
    );
}

#[test]
fn a_refused_write_names_the_change_and_the_permission() {
    let github = github(Live::drifted()).with_api_write_error(
        WriteMethod::Patch,
        REPO,
        403,
        "Resource not accessible by integration",
    );

    let error = run(&github, &cmd(true), None).unwrap_err();
    let report = format!("{error:?}");
    assert!(report.contains("Couldn't update settings"), "{report}");
    assert!(report.contains("Administration: write"), "{report}");
    assert_eq!(writes(&github).len(), 1);
}

#[test]
fn it_refuses_when_it_cant_read_the_squash_title_github_requires() {
    let mut live = Live::drifted();
    live.settings
        .as_object_mut()
        .unwrap()
        .remove("squash_merge_commit_title");
    let github = github(live);

    let error = run(&github, &cmd(true), None).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Can't read squash_merge_commit_title"),
        "{error}"
    );
    assert!(writes(&github).is_empty());
}

#[test]
fn a_rejected_write_shows_githubs_message_without_the_permission_help() {
    let github = github(Live::drifted()).with_api_write_error(
        WriteMethod::Patch,
        REPO,
        422,
        "Validation Failed",
    );

    let error = run(&github, &cmd(true), None).unwrap_err();
    let report = format!("{error:?}");
    assert!(report.contains("HTTP 422"), "{report}");
    assert!(report.contains("Validation Failed"), "{report}");
    assert!(!report.contains("Administration: write"), "{report}");
}
