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

    [policy.variables]
    RELEASE_BOT_LOGIN = { actor = "release-app" }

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
    copilot_extra_approval = true
    bypass = [{ actor = "release-app", mode = "always" }]
"#};

const REPO: &str = "repos/acme/widgets";
const VARIABLE: &str = "/actions/variables/RELEASE_BOT_LOGIN";
const GITHUB_ACTIONS_ID: u64 = 15368;

fn path(suffix: &str) -> String {
    format!("{REPO}{suffix}")
}

/// The repository's settings, rulesets and `RELEASE_BOT_LOGIN` as GitHub
/// serves them, changed by the writes `policy apply` sends as GitHub would
/// change them.
struct Live {
    settings: Value,
    rulesets: BTreeMap<u64, Value>,
    /// `RELEASE_BOT_LOGIN`'s value, or `None` when it isn't set.
    release_bot_login: Option<String>,
}

impl Live {
    /// A repository whose squash commit message, "release branches" exclude
    /// and bypass list differ from `FILE`, that lacks "trunk: merge gate", and
    /// that has an undeclared ruleset requiring checks on the trunk.
    /// `RELEASE_BOT_LOGIN` is already right.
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
            release_bot_login: Some("apollo-marvin[bot]".into()),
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
        match &self.release_bot_login {
            Some(value) => github.with_api_response(
                path(VARIABLE),
                json!({ "name": "RELEASE_BOT_LOGIN", "value": value }),
            ),
            None => github.with_api_status(path(VARIABLE), 404),
        };
    }

    fn write(&mut self, method: WriteMethod, path: &str, body: Option<&Value>) {
        let id = |path: &str| -> u64 { path.strip_prefix("/rulesets/").unwrap().parse().unwrap() };
        let body = body.cloned().unwrap_or_default();
        match (method, path.strip_prefix(REPO).unwrap()) {
            (WriteMethod::Patch, "") => {
                for (key, value) in body.as_object().unwrap() {
                    self.settings[key] = value.clone();
                }
            }
            (WriteMethod::Post, "/actions/variables") => {
                assert_eq!(body["name"], "RELEASE_BOT_LOGIN");
                assert!(self.release_bot_login.is_none(), "variable already exists");
                self.release_bot_login = Some(body["value"].as_str().unwrap().into());
            }
            (WriteMethod::Patch, VARIABLE) => {
                assert!(self.release_bot_login.is_some(), "variable doesn't exist");
                self.release_bot_login = Some(body["value"].as_str().unwrap().into());
            }
            (WriteMethod::Post, "/rulesets") => {
                let id = self.rulesets.keys().max().unwrap_or(&0) + 1;
                self.rulesets.insert(id, body);
            }
            (WriteMethod::Put, path) => {
                self.rulesets.insert(id(path), body);
            }
            (WriteMethod::Delete, path) => {
                self.rulesets.remove(&id(path));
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

fn cmd(yes: bool, prune: bool) -> ApplyCmd {
    ApplyCmd {
        dry_run: false,
        yes,
        prune,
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

fn plan(github: &FakeGithubOps, prune: bool) -> String {
    let file = RepositoryFile::parse(FILE).unwrap();
    let api = Api::new(github, "acme/widgets");
    let comparison = policy::compare(&file, &api).unwrap();
    Plan::new(&file, comparison, prune, &api)
        .unwrap()
        .to_string()
}

#[test]
fn apply_makes_the_repository_match_and_a_second_run_changes_nothing() {
    let github = github(Live::drifted());

    assert_eq!(run(&github, &cmd(true, true), None).unwrap(), 0);
    assert_eq!(
        writes(&github),
        [
            (WriteMethod::Patch, REPO.to_string()),
            (WriteMethod::Put, path("/rulesets/1")),
            (WriteMethod::Post, path("/rulesets")),
            (WriteMethod::Delete, path("/rulesets/2")),
        ]
    );
    assert_eq!(
        github.api_writes()[0].2,
        Some(json!({
            "squash_merge_commit_title": "PR_TITLE",
            "squash_merge_commit_message": "COMMIT_MESSAGES",
        }))
    );

    assert_eq!(run(&github, &cmd(true, true), None).unwrap(), 0);
    assert_eq!(writes(&github).len(), 4);
}

#[test]
fn rulesets_are_sent_with_full_refs_actor_ids_and_check_apps() {
    let github = github(Live::drifted());
    run(&github, &cmd(true, false), None).unwrap();

    let bodies: BTreeMap<String, Value> = github
        .api_writes()
        .into_iter()
        .filter_map(|(_, _, body)| Some((body.as_ref()?["name"].as_str()?.to_string(), body?)))
        .collect();
    assert_eq!(
        bodies["trunk: merge gate"],
        json!({
            "name": "trunk: merge gate",
            "target": "branch",
            "enforcement": "active",
            "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
            "rules": [
                { "type": "pull_request", "parameters": {
                    "required_approving_review_count": 0,
                    "dismiss_stale_reviews_on_push": false,
                    "require_code_owner_review": false,
                    "require_last_push_approval": false,
                    "required_review_thread_resolution": false,
                    "allowed_merge_methods": ["squash"],
                } },
                { "type": "required_status_checks", "parameters": {
                    "required_status_checks": [
                        { "context": "Test (linux)", "integration_id": GITHUB_ACTIONS_ID },
                    ],
                    "strict_required_status_checks_policy": false,
                } },
                { "type": "non_fast_forward" },
            ],
            "bypass_actors": [],
        })
    );
    assert_eq!(
        bodies["release branches"]["conditions"],
        json!({ "ref_name": {
            "include": ["refs/heads/release/*"],
            "exclude": ["refs/heads/release/*-prep"],
        } })
    );
    assert_eq!(
        bodies["release branches"]["bypass_actors"],
        json!([{ "actor_id": 100, "actor_type": "Integration", "bypass_mode": "always" }])
    );
    // "release branches" sets copilot_extra_approval; the merge gate's body above leaves it out because it doesn't.
    assert_eq!(
        bodies["release branches"]["rules"][0]["parameters"]["require_extra_approval_for_unattributed_changes"],
        json!(true)
    );
}

#[test]
fn plan_lists_changes_in_order_and_warns_when_a_new_ruleset_shares_refs() {
    let github = github(Live::drifted());

    assert_eq!(
        plan(&github, true),
        indoc! {r#"
            Changes:
              update settings: squash_merge_commit_message from "BLANK" to "COMMIT_MESSAGES", resending squash_merge_commit_title as "PR_TITLE" because GitHub requires it
              update ruleset "release branches": copilot_extra_approval, exclude, bypass role admin
              create ruleset "trunk: merge gate"
              delete ruleset "Required status checks"
            warning: ruleset "trunk: merge gate" will be created on refs that "Required status checks" also target. Each applies until it's deleted, which policy apply --prune does for undeclared rulesets, so until then a PR must pass the required checks of all of them, or an admin must bypass a ruleset to merge.
        "#}
    );
}

#[test]
fn the_shared_refs_warning_reads_full_refs_and_the_default_branch() {
    let mut live = Live::drifted();
    live.rulesets.get_mut(&2).unwrap()["conditions"]["ref_name"]["include"] =
        json!(["refs/heads/main"]);
    let github = github(live);

    assert!(plan(&github, true).contains(
        r#"warning: ruleset "trunk: merge gate" will be created on refs that "Required status checks" also target."#
    ));
}

#[test]
fn undeclared_rulesets_are_kept_without_prune() {
    let github = github(Live::drifted());

    assert_eq!(run(&github, &cmd(true, false), None).unwrap(), 0);
    assert!(
        !writes(&github)
            .iter()
            .any(|(method, _)| *method == WriteMethod::Delete)
    );
    assert!(plan(&github, false).starts_with(indoc! {r#"
        Nothing to change.
        Rulesets .build-tools/config.toml doesn't declare, kept (pass --prune to delete them):
          "Required status checks"
    "#}));
}

#[test]
fn dry_run_writes_nothing() {
    let github = github(Live::drifted());
    let dry_run = ApplyCmd {
        dry_run: true,
        yes: false,
        prune: true,
    };

    assert_eq!(run(&github, &dry_run, None).unwrap(), 0);
    assert!(writes(&github).is_empty());
}

#[test]
fn without_a_terminal_it_refuses_unless_yes_is_passed() {
    let github = github(Live::drifted());

    let error = run(&github, &cmd(false, false), None).unwrap_err();
    assert_eq!(error.to_string(), "Can't ask here, so pass --yes");
    assert!(writes(&github).is_empty());
}

#[test]
fn it_writes_only_once_confirmed() {
    let github = github(Live::drifted());

    assert_eq!(
        run(&github, &cmd(false, false), Some(&|| Ok(false))).unwrap(),
        1
    );
    assert!(writes(&github).is_empty());

    assert_eq!(
        run(&github, &cmd(false, false), Some(&|| Ok(true))).unwrap(),
        0
    );
    assert!(!writes(&github).is_empty());
}

#[test]
fn it_refuses_to_run_in_ci() {
    let github = github(Live::drifted());
    let mut ctx = context(&github);
    ctx.ci.enabled = true;

    let error = cmd(true, true).apply(&ctx, None).unwrap_err();
    assert!(error.to_string().contains("doesn't run in CI"), "{error}");
    assert!(writes(&github).is_empty());
}

#[test]
fn it_refuses_to_write_while_anything_is_unverified() {
    let github = github(Live::drifted()).with_api_status(path(VARIABLE), 403);

    let error = run(&github, &cmd(true, true), None).unwrap_err();
    assert!(error.to_string().contains("couldn't be read"), "{error}");
    assert!(writes(&github).is_empty());
}

#[test]
fn classic_protection_is_left_for_an_admin() {
    let github = github(Live::drifted())
        .with_api_response(
            path("/branches?protected=true&per_page=100"),
            json!([{ "name": "main" }]),
        )
        .with_api_response(path("/branches/main/protection"), json!({}));

    run(&github, &cmd(true, true), None).unwrap();
    assert!(
        writes(&github)
            .iter()
            .all(|(_, path)| !path.contains("protection"))
    );
    let plan = plan(&github, true);
    assert!(
        plan.contains(concat!(
            "To fix by hand, because policy apply doesn't change them:\n",
            "  drift: classic_protection main\n",
            "    expected: \"none: rulesets only\"\n",
            "    actual:   \"classic branch protection\"\n",
        )),
        "{plan}"
    );
}

/// [`Live::drifted`] with `RELEASE_BOT_LOGIN` set to `value`, or unset.
fn release_bot_login(value: Option<&str>) -> FakeGithubOps {
    let mut live = Live::drifted();
    live.release_bot_login = value.map(str::to_string);
    github(live)
}

/// The writes `policy apply --prune` makes to [`Live::drifted`], in order,
/// ending with the create of a missing `RELEASE_BOT_LOGIN`.
fn writes_with_the_variable_last() -> Vec<(WriteMethod, String)> {
    vec![
        (WriteMethod::Patch, REPO.to_string()),
        (WriteMethod::Put, path("/rulesets/1")),
        (WriteMethod::Post, path("/rulesets")),
        (WriteMethod::Delete, path("/rulesets/2")),
        (WriteMethod::Post, path("/actions/variables")),
    ]
}

#[test]
fn a_missing_release_bot_login_is_created_after_every_rule_change() {
    let github = release_bot_login(None);
    let plan = plan(&github, true);
    assert!(
        plan.contains(concat!(
            "  delete ruleset \"Required status checks\"\n",
            "  create variable RELEASE_BOT_LOGIN as \"apollo-marvin[bot]\"\n",
        )),
        "{plan}"
    );

    assert_eq!(run(&github, &cmd(true, true), None).unwrap(), 0);
    assert_eq!(writes(&github), writes_with_the_variable_last());
    assert_eq!(
        github.api_writes()[4].2,
        Some(json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }))
    );

    assert_eq!(run(&github, &cmd(true, true), None).unwrap(), 0);
    assert_eq!(writes(&github).len(), 5);
}

#[test]
fn a_wrong_release_bot_login_is_updated() {
    let github = release_bot_login(Some("someone-else[bot]"));
    assert!(plan(&github, true).contains(
        r#"  update variable RELEASE_BOT_LOGIN from "someone-else[bot]" to "apollo-marvin[bot]""#
    ));

    run(&github, &cmd(true, true), None).unwrap();
    let variable_writes: Vec<_> = github
        .api_writes()
        .into_iter()
        .filter(|(_, path, _)| path.contains("/actions/variables"))
        .collect();
    assert_eq!(
        variable_writes,
        [(
            WriteMethod::Patch,
            path(VARIABLE),
            Some(json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" })),
        )]
    );
}

#[test]
fn a_right_release_bot_login_is_left_alone() {
    let github = release_bot_login(Some("apollo-marvin[bot]"));

    assert!(!plan(&github, true).contains("variable"));
    run(&github, &cmd(true, true), None).unwrap();
    assert!(
        writes(&github)
            .iter()
            .all(|(_, path)| !path.contains("/actions/variables"))
    );
}

#[test]
fn a_refused_variable_write_names_variables_write_and_stops() {
    let github = release_bot_login(None).with_api_write_error(
        WriteMethod::Post,
        path("/actions/variables"),
        403,
        "Resource not accessible by integration",
    );

    let error = run(&github, &cmd(true, true), None).unwrap_err();
    let report = format!("{error:?}");
    assert!(
        report.contains("Couldn't create variable RELEASE_BOT_LOGIN"),
        "{report}"
    );
    assert!(report.contains("Variables: write"), "{report}");
    assert!(!report.contains("Administration: write"), "{report}");
    // Every rule change was made before the refused variable write.
    assert_eq!(writes(&github), writes_with_the_variable_last());
}

#[test]
fn a_refused_write_names_the_change_and_the_permission() {
    let github = github(Live::drifted()).with_api_write_error(
        WriteMethod::Patch,
        REPO,
        403,
        "Resource not accessible by integration",
    );

    let error = run(&github, &cmd(true, true), None).unwrap_err();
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
    let github = github(live)
        .with_graphql_response("RepositoryMergeSettings", json!({ "repository": null }));

    let error = run(&github, &cmd(true, true), None).unwrap_err();
    let report = format!("{error:?}");
    assert!(
        report.contains("Can't read squash_merge_commit_title"),
        "{report}"
    );
    assert!(report.contains("Contents: write"), "{report}");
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

    let error = run(&github, &cmd(true, true), None).unwrap_err();
    let report = format!("{error:?}");
    assert!(report.contains("HTTP 422"), "{report}");
    assert!(report.contains("Validation Failed"), "{report}");
    assert!(!report.contains("Administration: write"), "{report}");
}
