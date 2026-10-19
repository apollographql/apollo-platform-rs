use super::api::ActorRef;
use super::file::BypassActor;
use super::report::{Drift, DriftKind, Report, Unverified};
use super::{Api, Outcome, RepositoryFile, check};
use crate::services::FakeGithubOps;
use indoc::indoc;
use serde_json::{Value, json};

const FILE: &str = indoc! {r#"
    version = 1

    [policy.settings]
    allow_merge_commit = false
    squash_merge_commit_title = "PR_TITLE"

    [actors.release-app]
    login = "apollo-marvin[bot]"
    bypass = { app = "apollo-marvin" }

    [actors.dependency-bot]
    login = "svc-secops"
    bypass = { user = "svc-secops" }

    [actors.maintainers]
    bypass = { team = "acme/maintainers" }

    [actors.maintain-role]
    bypass = { role = "maintain" }

    [policy.variables]
    RELEASE_BOT_LOGIN = { actor = "release-app" }

    [policy.checks.actions]
    app = "github-actions"
    names = ["Test (linux)", "Validate PR"]

    [[policy.ruleset]]
    name = "trunk: merge gate"
    branches = ["~DEFAULT_BRANCH"]
    merge_methods = ["squash"]
    required_checks = "actions"
    block_force_push = true

    [[policy.ruleset]]
    name = "trunk: review"
    branches = ["~DEFAULT_BRANCH"]
    merge_methods = ["squash"]
    required_approvals = 1
    copilot_extra_approval = true
    bypass = [
      { actor = "release-app", mode = "pull_request" },
      { actor = "dependency-bot", mode = "exempt" },
    ]

    [[policy.ruleset]]
    name = "release branches"
    branches = ["release/*"]
    exclude = ["release/*-prep"]
    block_deletion = true
    bypass = [
      { actor = "maintainers", mode = "always" },
      { actor = "maintain-role", mode = "always" },
    ]
"#};

const REPO: &str = "repos/acme/widgets";
const RELEASE_APP_ID: u64 = 100;
const SVC_SECOPS_ID: u64 = 200;
const MAINTAINERS_ID: u64 = 300;
const GITHUB_ACTIONS_ID: u64 = 15368;

fn merge_gate() -> Value {
    json!({
        "id": 1,
        "name": "trunk: merge gate",
        "target": "branch",
        "enforcement": "active",
        "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
        "rules": [
            { "type": "pull_request", "parameters": {
                "required_approving_review_count": 0,
                "dismiss_stale_reviews_on_push": false,
                "allowed_merge_methods": ["squash"],
            } },
            { "type": "required_status_checks", "parameters": { "required_status_checks": [
                { "context": "Test (linux)", "integration_id": GITHUB_ACTIONS_ID },
                { "context": "Validate PR", "integration_id": GITHUB_ACTIONS_ID },
            ] } },
            { "type": "non_fast_forward" },
        ],
        "bypass_actors": [],
    })
}

fn review(release_app_mode: &str) -> Value {
    json!({
        "id": 2,
        "name": "trunk: review",
        "target": "branch",
        "enforcement": "active",
        "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
        "rules": [
            { "type": "pull_request", "parameters": {
                "required_approving_review_count": 1,
                "dismiss_stale_reviews_on_push": false,
                "allowed_merge_methods": ["squash"],
                "require_code_owner_review": false,
                "require_extra_approval_for_unattributed_changes": true,
                "dismissal_restriction": { "enabled": false, "allowed_actors": [] },
            } },
        ],
        "bypass_actors": [
            { "actor_id": RELEASE_APP_ID, "actor_type": "Integration", "bypass_mode": release_app_mode },
            { "actor_id": SVC_SECOPS_ID, "actor_type": "User", "bypass_mode": "exempt" },
        ],
    })
}

fn release_branches() -> Value {
    json!({
        "id": 3,
        "name": "release branches",
        "target": "branch",
        "enforcement": "active",
        "conditions": { "ref_name": {
            "include": ["refs/heads/release/*"],
            "exclude": ["refs/heads/release/*-prep"],
        } },
        "rules": [{ "type": "deletion" }],
        "bypass_actors": [
            { "actor_id": MAINTAINERS_ID, "actor_type": "Team", "bypass_mode": "always" },
            { "actor_id": 2, "actor_type": "RepositoryRole", "bypass_mode": "always" },
        ],
    })
}

fn path(suffix: &str) -> String {
    format!("{REPO}{suffix}")
}

fn rulesets_list(rulesets: &[(u64, &str)]) -> Value {
    rulesets
        .iter()
        .map(|(id, name)| json!({ "id": id, "name": name, "source_type": "Repository" }))
        .chain([json!({ "id": 9, "name": "org baseline", "source_type": "Organization" })])
        .collect()
}

/// A repository that matches `FILE`. One PR into main carries both required
/// checks; the other carries only `Test (linux)`, so a check counts when it
/// reported on any recent PR head. Neither has commit statuses.
fn matching_repository() -> FakeGithubOps {
    FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({
                "default_branch": "main",
                "allow_merge_commit": false,
                "squash_merge_commit_title": "PR_TITLE",
            }),
        )
        .with_api_response("apps/apollo-marvin", json!({ "id": RELEASE_APP_ID }))
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response("users/svc-secops", json!({ "id": SVC_SECOPS_ID }))
        .with_api_response(
            "orgs/acme/teams/maintainers",
            json!({ "id": MAINTAINERS_ID }),
        )
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[
                (1, "trunk: merge gate"),
                (2, "trunk: review"),
                (3, "release branches"),
            ]),
        )
        .with_api_response(path("/rulesets/1"), merge_gate())
        .with_api_response(path("/rulesets/2"), review("pull_request"))
        .with_api_response(path("/rulesets/3"), release_branches())
        .with_api_response(
            path("/branches?protected=true&per_page=100"),
            json!([{ "name": "main" }]),
        )
        .with_api_status(path("/branches/main/protection"), 404)
        .with_api_response(
            path("/actions/variables/RELEASE_BOT_LOGIN"),
            json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
        )
        .with_api_response(
            path("/pulls?state=all&per_page=100"),
            json!([
                { "base": { "ref": "main" }, "head": { "sha": "renovate-head" } },
                { "base": { "ref": "main" }, "head": { "sha": "feature-head" } },
            ]),
        )
        .with_api_response(
            path("/commits/renovate-head/check-runs?per_page=100"),
            json!({ "check_runs": [
                { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
            ] }),
        )
        .with_api_response(
            path("/commits/feature-head/check-runs?per_page=100"),
            json!({ "check_runs": [
                { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
                { "name": "Validate PR", "app": { "id": GITHUB_ACTIONS_ID } },
            ] }),
        )
        .with_api_response(
            path("/commits/renovate-head/statuses?per_page=100"),
            json!([]),
        )
        .with_api_response(
            path("/commits/feature-head/statuses?per_page=100"),
            json!([]),
        )
}

fn run(github: FakeGithubOps) -> Report {
    let file = RepositoryFile::parse(FILE).unwrap();
    check(&file, &Api::new(&github, "acme/widgets")).unwrap()
}

/// The field of each drift item, which for these tests are all ruleset items.
fn fields(report: &Report) -> Vec<&str> {
    report
        .items
        .iter()
        .map(|drift| drift.field.as_deref().unwrap_or_else(|| panic!("{report}")))
        .collect()
}

fn unverified(report: &Report) -> Vec<(&str, &str)> {
    report
        .unverified
        .iter()
        .map(
            |Unverified {
                 item, permission, ..
             }| (item.as_str(), *permission),
        )
        .collect()
}

#[test]
fn matching_repository_is_clean() {
    let report = run(matching_repository());
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
    assert_eq!(
        report.to_string(),
        "The repository matches the rules in config.toml.\n"
    );
    assert_eq!(
        report.to_json(),
        json!({"result": "clean", "items": [], "unverified": []})
    );
}

#[test]
fn release_app_bypass_wider_than_declared_is_drift() {
    let report =
        run(matching_repository().with_api_response(path("/rulesets/2"), review("always")));
    assert_eq!(
        report.items,
        [Drift {
            kind: DriftKind::Ruleset,
            name: "trunk: review".into(),
            field: Some("bypass release-app".into()),
            expected: json!("pull_request"),
            actual: json!("always"),
            critical: false,
        }]
    );
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: review" bypass release-app
              expected: "pull_request"
              actual:   "always"
        "#}
    );
}

#[test]
fn json_gives_the_ruleset_and_the_field_separately() {
    let report = run(matching_repository()
        .with_api_response(path("/rulesets/2"), review("always"))
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[(2, "trunk: review"), (3, "release branches")]),
        ));
    assert_eq!(
        report.to_json()["items"],
        json!([
            {
                "kind": "ruleset",
                "name": "trunk: merge gate",
                "field": null,
                "expected": "declared",
                "actual": "missing",
                "critical": true,
            },
            {
                "kind": "ruleset",
                "name": "trunk: review",
                "field": "bypass release-app",
                "expected": "pull_request",
                "actual": "always",
                "critical": false,
            },
        ])
    );
}

#[test]
fn missing_release_app_bypass_is_drift() {
    let mut live = review("pull_request");
    live["bypass_actors"].as_array_mut().unwrap().remove(0);
    let report = run(matching_repository().with_api_response(path("/rulesets/2"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: review" bypass release-app
              expected: "pull_request"
              actual:   not set
        "#}
    );
}

#[test]
fn undeclared_bypass_entries_are_named_by_role_and_kind() {
    let mut live = merge_gate();
    live["bypass_actors"] = json!([
        { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" },
        { "actor_id": null, "actor_type": "DeployKey", "bypass_mode": "always" },
    ]);
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    assert_eq!(fields(&report), ["bypass deploy keys", "bypass role admin"]);
}

#[test]
fn repository_roles_resolve_to_githubs_fixed_ids() {
    let github = FakeGithubOps::new();
    let api = Api::new(&github, "acme/widgets");
    for (role, id) in [("maintain", 2), ("write", 4), ("admin", 5)] {
        assert_eq!(
            api.resolve(&BypassActor::Role(role.into())).unwrap(),
            Some(ActorRef {
                actor_type: "RepositoryRole".into(),
                id: Some(id),
            })
        );
    }
    let error = api
        .resolve(&BypassActor::Role("triage".into()))
        .unwrap_err();
    assert!(error.to_string().contains("role \"triage\""), "{error}");
}

#[test]
fn merge_commits_allowed_is_critical_drift() {
    let mut live = merge_gate();
    live["rules"][0]["parameters"]["allowed_merge_methods"] = json!(["merge", "squash"]);
    let report = run(matching_repository()
        .with_api_response(path("/rulesets/1"), live)
        .with_api_response(
            REPO,
            json!({
                "default_branch": "main",
                "allow_merge_commit": true,
                "squash_merge_commit_title": "PR_TITLE",
            }),
        ));
    let critical: Vec<(&str, Option<&str>)> = report
        .items
        .iter()
        .filter(|drift| drift.critical)
        .map(|drift| (drift.name.as_str(), drift.field.as_deref()))
        .collect();
    assert_eq!(
        critical,
        [
            ("allow_merge_commit", None),
            ("trunk: merge gate", Some("merge_methods"))
        ]
    );
    assert!(
        report
            .to_string()
            .starts_with("drift (critical): setting allow_merge_commit\n"),
        "{report}"
    );
}

#[test]
fn squash_only_where_no_merge_methods_are_declared_is_not_critical() {
    let mut live = release_branches();
    live["rules"].as_array_mut().unwrap().push(json!({
        "type": "pull_request",
        "parameters": {
            "required_approving_review_count": 0,
            "dismiss_stale_reviews_on_push": false,
            "allowed_merge_methods": ["squash"],
        },
    }));
    let report = run(matching_repository().with_api_response(path("/rulesets/3"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "release branches" merge_methods
              expected: not set
              actual:   ["squash"]
        "#}
    );
}

#[test]
fn required_check_from_another_app_is_drift() {
    let mut live = merge_gate();
    live["rules"][1]["parameters"]["required_status_checks"][1]["integration_id"] = json!(254);
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: merge gate" required_checks
              expected: ["Test (linux) from github-actions","Validate PR from github-actions"]
              actual:   ["Test (linux) from github-actions","Validate PR from app 254"]
        "#}
    );
}

#[test]
fn live_rules_the_file_has_no_key_for_are_drift() {
    let mut live = merge_gate();
    let rules = live["rules"].as_array_mut().unwrap();
    rules[0]["parameters"]["require_code_owner_review"] = json!(true);
    rules.push(json!({ "type": "required_signatures" }));
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: merge gate" pull_request.require_code_owner_review
              expected: not set
              actual:   true
            drift: ruleset "trunk: merge gate" required_signatures
              expected: not set
              actual:   true
        "#}
    );
}

#[test]
fn copilot_extra_approval_on_where_the_file_leaves_it_unset_is_drift() {
    let mut live = merge_gate();
    live["rules"][0]["parameters"]["require_extra_approval_for_unattributed_changes"] = json!(true);
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: merge gate" copilot_extra_approval
              expected: not set
              actual:   true
        "#}
    );
}

#[test]
fn copilot_extra_approval_off_where_the_file_sets_it_is_drift() {
    for value in [json!(false), Value::Null] {
        let mut live = review("pull_request");
        live["rules"][0]["parameters"]["require_extra_approval_for_unattributed_changes"] =
            value.clone();
        let report = run(matching_repository().with_api_response(path("/rulesets/2"), live));
        assert_eq!(
            fields(&report),
            ["copilot_extra_approval"],
            "live {value}: {report}"
        );
        assert_eq!(report.items[0].expected, json!(true));
    }
}

#[test]
fn renamed_required_check_is_drift() {
    let report = run(matching_repository().with_api_response(
        path("/commits/feature-head/check-runs?per_page=100"),
        json!({ "check_runs": [
            { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
            { "name": "Validate pull request", "app": { "id": GITHUB_ACTIONS_ID } },
        ] }),
    ));
    let names: Vec<&str> = report
        .items
        .iter()
        .map(|drift| drift.name.as_str())
        .collect();
    assert_eq!(names, ["Validate PR from github-actions on PRs into main"]);
}

#[test]
fn branch_with_no_recent_prs_has_no_check_to_verify() {
    let report =
        run(matching_repository()
            .with_api_response(path("/pulls?state=all&per_page=100"), json!([])));
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn check_run_from_another_app_does_not_count() {
    let report = run(matching_repository().with_api_response(
        path("/commits/feature-head/check-runs?per_page=100"),
        json!({ "check_runs": [
            { "name": "Validate PR", "app": { "id": 1 } },
        ] }),
    ));
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].kind, DriftKind::RequiredCheck);
    assert_eq!(
        report.items[0].name,
        "Validate PR from github-actions on PRs into main"
    );
}

#[test]
fn undeclared_ruleset_is_listed_with_its_rules_and_bypass_list() {
    let mut undeclared = review("always");
    undeclared["name"] = json!("Pull requirements");
    undeclared["bypass_actors"] = json!([
        { "actor_id": RELEASE_APP_ID, "actor_type": "Integration", "bypass_mode": "always" },
        { "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" },
    ]);
    let report = run(matching_repository()
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[
                (1, "trunk: merge gate"),
                (2, "trunk: review"),
                (3, "release branches"),
                (4, "Pull requirements"),
            ]),
        )
        .with_api_response(path("/rulesets/4"), undeclared));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "Pull requirements"
              expected: not set
              actual:   "active"
            drift: ruleset "Pull requirements" copilot_extra_approval
              expected: not set
              actual:   true
            drift: ruleset "Pull requirements" include
              expected: not set
              actual:   ["~DEFAULT_BRANCH"]
            drift: ruleset "Pull requirements" merge_methods
              expected: not set
              actual:   ["squash"]
            drift: ruleset "Pull requirements" required_approvals
              expected: not set
              actual:   1
            drift: ruleset "Pull requirements" target
              expected: not set
              actual:   "branch"
            drift: ruleset "Pull requirements" bypass release-app
              expected: not set
              actual:   "always"
            drift: ruleset "Pull requirements" bypass role admin
              expected: not set
              actual:   "always"
        "#}
    );
}

#[test]
fn missing_declared_ruleset_is_one_item() {
    let report = run(matching_repository().with_api_response(
        path("/rulesets?per_page=100"),
        rulesets_list(&[(1, "trunk: merge gate")]),
    ));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift (critical): ruleset "trunk: review"
              expected: "declared"
              actual:   "missing"
            drift: ruleset "release branches"
              expected: "declared"
              actual:   "missing"
        "#}
    );
}

#[test]
fn unreadable_ruleset_list_is_unverified() {
    let report = run(matching_repository().with_api_status(path("/rulesets?per_page=100"), 403));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [("ruleset list", "Administration: read")]
    );
}

#[test]
fn team_that_cant_be_looked_up_leaves_unmatched_team_entries_unverified() {
    let report = run(matching_repository().with_api_status("orgs/acme/teams/maintainers", 404));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [
            (
                r#"actors.maintainers: team "acme/maintainers""#,
                "Members: read"
            ),
            (
                r#"ruleset "release branches" bypass team 300"#,
                "Members: read"
            ),
            (
                r#"ruleset "release branches" bypass maintainers"#,
                "Members: read"
            ),
        ]
    );
}

#[test]
fn classic_protection_on_a_covered_branch_is_drift() {
    let report =
        run(matching_repository().with_api_response(path("/branches/main/protection"), json!({})));
    assert_eq!(
        report.items,
        [Drift {
            kind: DriftKind::ClassicProtection,
            name: "main".into(),
            field: None,
            expected: json!("none: rulesets only"),
            actual: json!("classic branch protection"),
            critical: false,
        }]
    );
}

#[test]
fn app_that_cant_be_looked_up_leaves_unmatched_app_entries_unverified() {
    let report = run(matching_repository().with_api_status("apps/apollo-marvin", 404));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [
            (
                r#"actors.release-app: app "apollo-marvin""#,
                "a token that can see the app"
            ),
            (
                r#"ruleset "trunk: review" bypass app 100"#,
                "a token that can see the app"
            ),
            (
                r#"ruleset "trunk: review" bypass release-app"#,
                "a token that can see the app"
            ),
        ]
    );
}

#[test]
fn app_that_cant_be_looked_up_leaves_other_bypass_entries_compared() {
    let mut live = review("pull_request");
    live["bypass_actors"].as_array_mut().unwrap().extend([
        json!({ "actor_id": null, "actor_type": "DeployKey", "bypass_mode": "always" }),
        json!({ "actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always" }),
    ]);
    let report = run(matching_repository()
        .with_api_status("apps/apollo-marvin", 404)
        .with_api_response(path("/rulesets/2"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: review" bypass deploy keys
              expected: not set
              actual:   "always"
            drift: ruleset "trunk: review" bypass role admin
              expected: not set
              actual:   "always"
            unverified: actors.release-app: app "apollo-marvin" (needs a token that can see the app)
            unverified: ruleset "trunk: review" bypass app 100 (needs a token that can see the app)
            unverified: ruleset "trunk: review" bypass release-app (needs a token that can see the app)
        "#}
    );
}

#[test]
fn app_that_cant_be_looked_up_is_missing_when_no_app_can_bypass() {
    let mut live = review("pull_request");
    live["bypass_actors"].as_array_mut().unwrap().remove(0);
    let report = run(matching_repository()
        .with_api_status("apps/apollo-marvin", 404)
        .with_api_response(path("/rulesets/2"), live));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: ruleset "trunk: review" bypass release-app
              expected: "pull_request"
              actual:   not set
            unverified: actors.release-app: app "apollo-marvin" (needs a token that can see the app)
        "#}
    );
}

#[test]
fn app_with_an_id_in_the_file_is_not_looked_up() {
    let file = FILE.replace(
        r#"bypass = { app = "apollo-marvin" }"#,
        &format!(r#"bypass = {{ app = "apollo-marvin", id = {RELEASE_APP_ID} }}"#),
    );
    let file = RepositoryFile::parse(&file).unwrap();
    let github =
        matching_repository().with_api_error("apps/apollo-marvin", 500, "the app was looked up");
    let report = check(&file, &Api::new(&github, "acme/widgets")).unwrap();
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn user_that_cant_be_looked_up_leaves_unmatched_user_entries_unverified() {
    let report = run(matching_repository().with_api_status("users/svc-secops", 404));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [
            (
                r#"actors.dependency-bot: user "svc-secops""#,
                "a GitHub account with that login"
            ),
            (
                r#"ruleset "trunk: review" bypass user 200"#,
                "a GitHub account with that login"
            ),
            (
                r#"ruleset "trunk: review" bypass dependency-bot"#,
                "a GitHub account with that login"
            ),
        ]
    );
}

#[test]
fn check_app_that_cant_be_looked_up_leaves_its_checks_unverified() {
    let report = run(matching_repository().with_api_status("apps/github-actions", 404));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [
            (
                r#"policy.checks.actions: app "github-actions""#,
                "a token that can see the app"
            ),
            (
                r#"ruleset "trunk: merge gate" required_checks"#,
                "a token that can see the app"
            ),
        ]
    );
}

#[test]
fn a_missing_declared_variable_is_drift() {
    let report =
        run(matching_repository()
            .with_api_status(path("/actions/variables/RELEASE_BOT_LOGIN"), 404));
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].kind, DriftKind::Variable);
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: variable RELEASE_BOT_LOGIN
              expected: "apollo-marvin[bot]"
              actual:   not set
        "#}
    );
}

#[test]
fn an_unreadable_declared_variable_is_unverified() {
    let report =
        run(matching_repository()
            .with_api_status(path("/actions/variables/RELEASE_BOT_LOGIN"), 403));
    assert!(report.items.is_empty(), "{report}");
    assert_eq!(
        unverified(&report),
        [("variable RELEASE_BOT_LOGIN", "Variables: read")]
    );
    assert_eq!(
        report.to_string(),
        "unverified: variable RELEASE_BOT_LOGIN (needs Variables: read)\n"
    );
    assert_eq!(
        report.to_json(),
        json!({
            "result": "partial",
            "items": [],
            "unverified": [{
                "item": "variable RELEASE_BOT_LOGIN",
                "permission": "Variables: read",
                "hidden_bypass": false,
            }],
        })
    );
}

#[test]
fn each_declared_variable_is_compared_with_its_own_value() {
    let file = RepositoryFile::parse(&FILE.replace(
        "[policy.variables]\n",
        "[policy.variables]\nREGION = \"eu\"\n",
    ))
    .unwrap();
    let github = matching_repository().with_api_response(
        path("/actions/variables/REGION"),
        json!({ "name": "REGION", "value": "us" }),
    );
    let report = check(&file, &Api::new(&github, "acme/widgets")).unwrap();
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: variable REGION
              expected: "eu"
              actual:   "us"
        "#}
    );
}

#[test]
fn rate_limits_and_bad_credentials_are_errors() {
    let file = RepositoryFile::parse(FILE).unwrap();
    for (status, message) in [
        (401, "Bad credentials"),
        (403, "API rate limit exceeded for installation ID 1"),
        (429, "Too Many Requests"),
    ] {
        let github = matching_repository().with_api_error(
            path("/actions/variables/RELEASE_BOT_LOGIN"),
            status,
            message,
        );
        let error = check(&file, &Api::new(&github, "acme/widgets")).unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
}

#[test]
fn unreadable_repository_is_an_error() {
    let file = RepositoryFile::parse(FILE).unwrap();
    let github = matching_repository().with_api_status(REPO, 404);
    let error = check(&file, &Api::new(&github, "acme/widgets")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("check the token and the repository name"),
        "{error}"
    );
}

#[test]
fn settings_rest_hides_are_read_from_graphql() {
    let report = run(matching_repository()
        .with_api_response(REPO, json!({ "default_branch": "main" }))
        .with_graphql_response(
            "RepositoryMergeSettings",
            json!({ "repository": { "mergeCommitAllowed": true, "squashMergeCommitTitle": "PR_TITLE" } }),
        ));
    assert_eq!(report.outcome(), Outcome::Drift, "{report}");
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift (critical): setting allow_merge_commit
              expected: false
              actual:   true
        "#}
    );
}

#[test]
fn setting_neither_rest_nor_graphql_returns_is_unverified() {
    let report = run(matching_repository()
        .with_api_response(REPO, json!({ "default_branch": "main" }))
        .with_graphql_response("RepositoryMergeSettings", json!({ "repository": null })));
    assert_eq!(
        unverified(&report),
        [
            ("setting allow_merge_commit", "Contents: write"),
            ("setting squash_merge_commit_title", "Contents: write"),
        ]
    );
}

#[test]
fn graphql_gets_the_repository_gh_found_when_none_is_given() {
    let counts = bypass_counts(&[("release branches", 1)]);
    let github = FakeGithubOps::new()
        .with_api_response(
            "repos/{owner}/{repo}",
            json!({ "full_name": "acme/widgets", "default_branch": "main" }),
        )
        .with_graphql_response(
            "RepositoryMergeSettings",
            json!({ "repository": { "mergeCommitAllowed": false } }),
        )
        .with_graphql_response("RulesetBypassCounts", counts);

    let api = Api::new(&github, "{owner}/{repo}");
    let repository = api.repository(&["allow_merge_commit"]).unwrap();
    assert_eq!(repository["allow_merge_commit"], json!(false));
    // Without a repository read first, the counts query reads it itself.
    let api = Api::new(&github, "{owner}/{repo}");
    assert_eq!(api.bypass_counts().unwrap()["release branches"], 1);

    let variables = vec![
        ("owner".to_string(), "acme".to_string()),
        ("name".to_string(), "widgets".to_string()),
    ];
    assert_eq!(
        github.graphql_queries(),
        [
            ("RepositoryMergeSettings".to_string(), variables.clone()),
            ("RulesetBypassCounts".to_string(), variables),
        ]
    );
}

#[test]
fn graphql_not_finding_the_repository_is_an_error() {
    let file = RepositoryFile::parse(FILE).unwrap();
    let github = matching_repository()
        .with_api_response(REPO, json!({ "default_branch": "main" }))
        .with_graphql_body(
            "RepositoryMergeSettings",
            json!({
                "data": { "repository": null },
                "errors": [{
                    "type": "NOT_FOUND",
                    "path": ["repository"],
                    "message": "Could not resolve to a Repository with the name 'acme/widgets'.",
                }],
            }),
        );
    let error = check(&file, &Api::new(&github, "acme/widgets")).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("Could not resolve to a Repository"),
        "{error}"
    );
}

#[test]
fn graphql_refusing_the_token_leaves_settings_unverified() {
    let report = run(matching_repository()
        .with_api_response(REPO, json!({ "default_branch": "main" }))
        .with_graphql_error(
            "RepositoryMergeSettings",
            403,
            "Resource not accessible by integration",
        ));
    assert_eq!(
        unverified(&report),
        [
            ("setting allow_merge_commit", "Contents: write"),
            ("setting squash_merge_commit_title", "Contents: write"),
        ]
    );
}

#[test]
fn graphql_rate_limits_and_server_errors_are_errors() {
    let file = RepositoryFile::parse(FILE).unwrap();
    for (status, message) in [
        (403, "API rate limit exceeded for installation ID 1"),
        (502, "Bad Gateway"),
    ] {
        let github = matching_repository()
            .with_api_response(REPO, json!({ "default_branch": "main" }))
            .with_graphql_error("RepositoryMergeSettings", status, message);
        let error = check(&file, &Api::new(&github, "acme/widgets")).unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
    }
}

/// `live` as GitHub returns it to a token without Administration: write: no
/// bypass list, and the caller's own bypass mode.
fn hidden(mut live: Value, current_user_can_bypass: &str) -> Value {
    live.as_object_mut().unwrap().remove("bypass_actors");
    live["current_user_can_bypass"] = json!(current_user_can_bypass);
    live
}

/// The GraphQL answer giving each named ruleset its bypass entry count.
fn bypass_counts(counts: &[(&str, u64)]) -> Value {
    let nodes: Vec<Value> = counts
        .iter()
        .map(|(name, count)| json!({ "name": name, "bypassActors": { "totalCount": count } }))
        .collect();
    json!({ "repository": { "rulesets": { "nodes": nodes } } })
}

/// [`matching_repository`] as a token without Administration: write sees it,
/// with the release app's own bypass mode and each list's count matching `FILE`.
/// The token's login is `viewer`.
fn hidden_bypass_repository(viewer: &str) -> FakeGithubOps {
    matching_repository()
        .with_graphql_response("Viewer", json!({ "viewer": { "login": viewer } }))
        .with_api_response(path("/rulesets/1"), hidden(merge_gate(), "never"))
        .with_api_response(
            path("/rulesets/2"),
            hidden(review("pull_request"), "pull_requests_only"),
        )
        .with_api_response(path("/rulesets/3"), hidden(release_branches(), "never"))
        .with_graphql_response(
            "RulesetBypassCounts",
            bypass_counts(&[
                ("trunk: merge gate", 0),
                ("trunk: review", 2),
                ("release branches", 2),
            ]),
        )
}

const RELEASE_APP_LOGIN: &str = "apollo-marvin[bot]";

fn hidden_bypass_entries(report: &Report) -> Vec<&str> {
    report
        .unverified
        .iter()
        .filter(|unverified| unverified.hidden_bypass)
        .map(|unverified| unverified.item.as_str())
        .collect()
}

#[test]
fn hidden_lists_list_only_entries_the_count_and_release_app_dont_account_for() {
    let report = run(hidden_bypass_repository(RELEASE_APP_LOGIN));
    assert!(report.items.is_empty(), "{report}");
    // The empty merge gate list and the release app's entry are verified.
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            unverified: ruleset "trunk: review" bypass entry dependency-bot (exempt) (not checked: GitHub shows bypass entries only to callers with Administration: write)
            unverified: ruleset "release branches" bypass entry maintain-role (always) (not checked: GitHub shows bypass entries only to callers with Administration: write)
            unverified: ruleset "release branches" bypass entry maintainers (always) (not checked: GitHub shows bypass entries only to callers with Administration: write)
        "#}
    );
    assert_eq!(
        report.to_json()["unverified"][0],
        json!({
            "item": r#"ruleset "trunk: review" bypass entry dependency-bot (exempt)"#,
            "permission": "Administration: write",
            "hidden_bypass": true,
        })
    );
}

#[test]
fn hidden_list_with_a_different_count_is_drift() {
    let report = run(
        hidden_bypass_repository(RELEASE_APP_LOGIN).with_graphql_response(
            "RulesetBypassCounts",
            bypass_counts(&[
                ("trunk: merge gate", 0),
                ("trunk: review", 2),
                ("release branches", 3),
            ]),
        ),
    );
    assert_eq!(
        report.items,
        [Drift {
            kind: DriftKind::Ruleset,
            name: "release branches".into(),
            field: Some("bypass count".into()),
            expected: json!(2),
            actual: json!(3),
            critical: false,
        }]
    );
}

#[test]
fn release_apps_own_bypass_differing_from_its_declared_mode_is_drift() {
    let report = run(hidden_bypass_repository(RELEASE_APP_LOGIN)
        .with_api_response(path("/rulesets/2"), hidden(review("always"), "always"))
        .with_api_response(path("/rulesets/1"), hidden(merge_gate(), "always")));
    let drift: Vec<_> = report
        .items
        .iter()
        .map(|drift| {
            (
                drift.name.as_str(),
                drift.field.as_deref(),
                &drift.expected,
                &drift.actual,
            )
        })
        .collect();
    assert_eq!(
        drift,
        [
            (
                "trunk: merge gate",
                Some("bypass release-app"),
                &Value::Null,
                &json!("always")
            ),
            (
                "trunk: review",
                Some("bypass release-app"),
                &json!("pull_request"),
                &json!("always")
            ),
        ]
    );
}

#[test]
fn release_app_is_recognised_with_or_without_bot_suffix() {
    for viewer in ["apollo-marvin", "apollo-marvin[bot]"] {
        let report = run(hidden_bypass_repository(viewer)
            .with_api_response(path("/rulesets/2"), hidden(review("always"), "always")));
        assert_eq!(
            fields(&report),
            ["bypass release-app"],
            "{viewer}: {report}"
        );
        assert!(
            !hidden_bypass_entries(&report)
                .iter()
                .any(|item| item.contains("release-app")),
            "{viewer}: {report}"
        );
    }
}

#[test]
fn counts_are_still_compared_when_the_viewer_cant_be_read() {
    let report = run(hidden_bypass_repository(RELEASE_APP_LOGIN)
        .with_graphql_response("Viewer", Value::Null)
        .with_graphql_response(
            "RulesetBypassCounts",
            bypass_counts(&[
                ("trunk: merge gate", 0),
                ("trunk: review", 2),
                ("release branches", 3),
            ]),
        ));
    assert_eq!(fields(&report), ["bypass count"], "{report}");
    assert!(
        hidden_bypass_entries(&report)
            .contains(&r#"ruleset "trunk: review" bypass entry release-app (pull_request)"#),
        "{report}"
    );
}

#[test]
fn another_callers_own_bypass_is_not_compared() {
    let report = run(hidden_bypass_repository("octocat").with_api_response(
        path("/rulesets/2"),
        hidden(review("pull_request"), "always"),
    ));
    assert!(report.items.is_empty(), "{report}");
    assert_eq!(
        hidden_bypass_entries(&report),
        [
            r#"ruleset "trunk: review" bypass entry release-app (pull_request)"#,
            r#"ruleset "trunk: review" bypass entry dependency-bot (exempt)"#,
            r#"ruleset "release branches" bypass entry maintain-role (always)"#,
            r#"ruleset "release branches" bypass entry maintainers (always)"#,
        ]
    );
}

#[test]
fn hidden_list_whose_count_cant_be_read_is_unverified() {
    let report = run(
        hidden_bypass_repository(RELEASE_APP_LOGIN).with_graphql_response(
            "RulesetBypassCounts",
            bypass_counts(&[("trunk: merge gate", 0), ("trunk: review", 2)]),
        ),
    );
    let unread = report
        .unverified
        .iter()
        .find(|unverified| !unverified.hidden_bypass)
        .unwrap();
    assert_eq!(
        (unread.item.as_str(), unread.permission),
        (
            r#"ruleset "release branches" bypass list"#,
            "Administration: read"
        )
    );
}

#[test]
fn unreadable_ruleset_detail_is_unverified() {
    let report = run(matching_repository().with_api_status(path("/rulesets/2"), 403));
    assert_eq!(report.outcome(), Outcome::Partial, "{report}");
    assert_eq!(
        unverified(&report),
        [(r#"ruleset "trunk: review""#, "Administration: read")]
    );
}

#[test]
fn undeclared_bypass_entries_cover_every_actor_kind() {
    let mut live = merge_gate();
    live["bypass_actors"] = json!([
        { "actor_id": null, "actor_type": "Anonymous", "bypass_mode": "always" },
        { "actor_id": 55, "actor_type": "Anonymous", "bypass_mode": "always" },
        { "actor_id": 777, "actor_type": "Integration", "bypass_mode": "always" },
        { "actor_id": null, "actor_type": "OrganizationAdmin", "bypass_mode": "always" },
        { "actor_id": 99, "actor_type": "RepositoryRole", "bypass_mode": "always" },
    ]);
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    assert_eq!(
        fields(&report),
        [
            "bypass Anonymous",
            "bypass Anonymous 55",
            "bypass app 777",
            "bypass organization admins",
            "bypass role 99",
        ]
    );
}

#[test]
fn unmanaged_rule_with_parameters_reports_them_as_drift() {
    let mut live = merge_gate();
    let rules = live["rules"].as_array_mut().unwrap();
    rules.push(json!({
        "type": "commit_message_pattern",
        "parameters": { "operator": "starts_with", "pattern": "JIRA-" },
    }));
    let report = run(matching_repository().with_api_response(path("/rulesets/1"), live));
    let drift = report
        .items
        .iter()
        .find(|drift| drift.field.as_deref() == Some("commit_message_pattern"))
        .unwrap_or_else(|| panic!("no commit_message_pattern drift in {report}"));
    assert_eq!(
        drift.actual,
        json!({ "operator": "starts_with", "pattern": "JIRA-" })
    );
}

#[test]
fn required_checks_group_without_an_app_is_not_looked_up() {
    let file = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [policy.checks.any]
        names = ["Validate PR"]

        [[policy.ruleset]]
        name = "trunk: merge gate"
        branches = ["~DEFAULT_BRANCH"]
        required_checks = "any"
    "#};
    let parsed = RepositoryFile::parse(file).unwrap();
    let live = json!({
        "id": 1,
        "name": "trunk: merge gate",
        "target": "branch",
        "enforcement": "active",
        "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
        "rules": [
            { "type": "required_status_checks", "parameters": { "required_status_checks": [
                { "context": "Validate PR" },
            ] } },
        ],
        "bypass_actors": [],
    });
    let github = FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[(1, "trunk: merge gate")]),
        )
        .with_api_response(path("/rulesets/1"), live)
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(path("/pulls?state=all&per_page=100"), json!([]));
    let report = check(&parsed, &Api::new(&github, "acme/widgets")).unwrap();
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn two_check_groups_can_name_the_same_app() {
    let file = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [policy.checks.a]
        app = "github-actions"
        names = ["Test (linux)"]

        [policy.checks.b]
        app = "github-actions"
        names = ["Validate PR"]

        [[policy.ruleset]]
        name = "trunk: merge gate"
        branches = ["~DEFAULT_BRANCH"]
        required_checks = "a"
    "#};
    let parsed = RepositoryFile::parse(file).unwrap();
    let live = json!({
        "id": 1,
        "name": "trunk: merge gate",
        "target": "branch",
        "enforcement": "active",
        "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
        "rules": [
            { "type": "required_status_checks", "parameters": { "required_status_checks": [
                { "context": "Test (linux)", "integration_id": GITHUB_ACTIONS_ID },
            ] } },
        ],
        "bypass_actors": [],
    });
    let github = FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[(1, "trunk: merge gate")]),
        )
        .with_api_response(path("/rulesets/1"), live)
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(path("/pulls?state=all&per_page=100"), json!([]));
    let report = check(&parsed, &Api::new(&github, "acme/widgets")).unwrap();
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn tag_targeted_rulesets_strip_the_tag_prefix() {
    let file = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [[policy.ruleset]]
        name = "release tags"
        tags = ["v*"]
        block_deletion = true
    "#};
    let parsed = RepositoryFile::parse(file).unwrap();
    let live = json!({
        "id": 1,
        "name": "release tags",
        "target": "tag",
        "enforcement": "active",
        "conditions": { "ref_name": { "include": ["refs/tags/v*"], "exclude": [] } },
        "rules": [{ "type": "deletion" }],
        "bypass_actors": [],
    });
    let github = FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[(1, "release tags")]),
        )
        .with_api_response(path("/rulesets/1"), live)
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(path("/pulls?state=all&per_page=100"), json!([]));
    let report = check(&parsed, &Api::new(&github, "acme/widgets")).unwrap();
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn required_check_missing_on_a_named_branch_names_the_pattern() {
    let file = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [policy.checks.ci]
        app = "github-actions"
        names = ["Test (linux)"]

        [[policy.ruleset]]
        name = "release branches"
        branches = ["release/*"]
        required_checks = "ci"
    "#};
    let parsed = RepositoryFile::parse(file).unwrap();
    let github = FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response(path("/rulesets?per_page=100"), json!([]))
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(
            path("/pulls?state=all&per_page=100"),
            json!([{ "base": { "ref": "release/1.0" }, "head": { "sha": "abc" } }]),
        )
        .with_api_response(
            path("/commits/abc/check-runs?per_page=100"),
            json!({ "check_runs": [] }),
        )
        .with_api_response(path("/commits/abc/statuses?per_page=100"), json!([]));
    let report = check(&parsed, &Api::new(&github, "acme/widgets")).unwrap();
    let required: Vec<&str> = report
        .items
        .iter()
        .filter(|drift| drift.kind == DriftKind::RequiredCheck)
        .map(|drift| drift.name.as_str())
        .collect();
    assert_eq!(
        required,
        ["Test (linux) from github-actions on PRs into release/*"]
    );
}

#[test]
fn checks_satisfied_by_an_earlier_head_skip_later_heads() {
    let report = run(matching_repository().with_api_response(
        path("/pulls?state=all&per_page=100"),
        json!([
            { "base": { "ref": "main" }, "head": { "sha": "feature-head" } },
            { "base": { "ref": "main" }, "head": { "sha": "unmocked-head" } },
        ]),
    ));
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn rulesets_sharing_a_branch_can_share_a_pr_head() {
    let file = indoc! {r#"
        version = 1

        [policy.settings]
        allow_merge_commit = false

        [actors.release-app]
        login = "apollo-marvin[bot]"

        [policy.checks.a]
        app = "github-actions"
        names = ["Test (linux)"]

        [policy.checks.b]
        app = "github-actions"
        names = ["Validate PR"]

        [[policy.ruleset]]
        name = "trunk: merge gate"
        branches = ["~DEFAULT_BRANCH"]
        required_checks = "a"

        [[policy.ruleset]]
        name = "trunk: review"
        branches = ["~DEFAULT_BRANCH"]
        required_checks = "b"
    "#};
    let parsed = RepositoryFile::parse(file).unwrap();
    let github = FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response(path("/rulesets?per_page=100"), json!([]))
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(
            path("/pulls?state=all&per_page=100"),
            json!([{ "base": { "ref": "main" }, "head": { "sha": "shared-head" } }]),
        )
        .with_api_response(
            path("/commits/shared-head/check-runs?per_page=100"),
            json!({ "check_runs": [
                { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
                { "name": "Validate PR", "app": { "id": GITHUB_ACTIONS_ID } },
            ] }),
        );
    let report = check(&parsed, &Api::new(&github, "acme/widgets")).unwrap();
    let required: Vec<&str> = report
        .items
        .iter()
        .filter(|drift| drift.kind == DriftKind::RequiredCheck)
        .map(|drift| drift.name.as_str())
        .collect();
    assert!(required.is_empty(), "{report}");
}

#[test]
fn forbidden_recent_pull_requests_are_unverified() {
    let report =
        run(matching_repository().with_api_status(path("/pulls?state=all&per_page=100"), 403));
    assert_eq!(
        unverified(&report),
        [("recent pull requests", "Pull requests: read")]
    );
}

#[test]
fn forbidden_check_runs_are_unverified() {
    let report = run(matching_repository()
        .with_api_status(path("/commits/renovate-head/check-runs?per_page=100"), 403));
    assert_eq!(
        unverified(&report),
        [("check runs on recent PRs", "Checks: read")]
    );
}

const CODECOV_ID: u64 = 254;

const CODECOV_FILE: &str = indoc! {r#"
    version = 1

    [policy.settings]
    allow_merge_commit = false

    [actors.release-app]
    login = "apollo-marvin[bot]"

    [policy.checks.actions]
    app = "github-actions"
    names = ["Test (linux)"]

    [policy.checks.codecov]
    app = "codecov"
    names = ["codecov/patch"]

    [[policy.ruleset]]
    name = "trunk: merge gate"
    branches = ["~DEFAULT_BRANCH"]
    required_checks = ["actions", "codecov"]
"#};

/// A repository matching `CODECOV_FILE`, whose one PR head carries both checks
/// as check runs, as Codecov reports them on pull requests.
fn codecov_repository() -> FakeGithubOps {
    FakeGithubOps::new()
        .with_api_response(
            REPO,
            json!({ "default_branch": "main", "allow_merge_commit": false }),
        )
        .with_api_response("apps/github-actions", json!({ "id": GITHUB_ACTIONS_ID }))
        .with_api_response("apps/codecov", json!({ "id": CODECOV_ID }))
        .with_api_response(
            path("/rulesets?per_page=100"),
            rulesets_list(&[(1, "trunk: merge gate")]),
        )
        .with_api_response(
            path("/rulesets/1"),
            json!({
                "id": 1,
                "name": "trunk: merge gate",
                "target": "branch",
                "enforcement": "active",
                "conditions": { "ref_name": { "include": ["~DEFAULT_BRANCH"], "exclude": [] } },
                "rules": [
                    { "type": "required_status_checks", "parameters": { "required_status_checks": [
                        { "context": "codecov/patch", "integration_id": CODECOV_ID },
                        { "context": "Test (linux)", "integration_id": GITHUB_ACTIONS_ID },
                    ] } },
                ],
                "bypass_actors": [],
            }),
        )
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(
            path("/pulls?state=all&per_page=100"),
            json!([{ "base": { "ref": "main" }, "head": { "sha": "pr-head" } }]),
        )
        .with_api_response(
            path("/commits/pr-head/check-runs?per_page=100"),
            json!({ "check_runs": [
                { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
                { "name": "codecov/patch", "app": { "id": CODECOV_ID } },
            ] }),
        )
}

/// `codecov_repository`, with Codecov reporting only commit statuses: `statuses` on the PR head.
fn codecov_statuses(statuses: Value) -> FakeGithubOps {
    codecov_repository()
        .with_api_response(
            path("/commits/pr-head/check-runs?per_page=100"),
            json!({ "check_runs": [
                { "name": "Test (linux)", "app": { "id": GITHUB_ACTIONS_ID } },
            ] }),
        )
        .with_api_response(path("/commits/pr-head/statuses?per_page=100"), statuses)
}

fn run_codecov(github: FakeGithubOps) -> Report {
    let file = RepositoryFile::parse(CODECOV_FILE).unwrap();
    check(&file, &Api::new(&github, "acme/widgets")).unwrap()
}

#[test]
fn ruleset_with_two_check_groups_matches_a_live_ruleset_with_both_apps_checks() {
    let report = run_codecov(codecov_repository());
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn codecov_status_satisfies_its_check_group() {
    let report = run_codecov(codecov_statuses(json!([
        { "context": "codecov/patch", "state": "success", "creator": { "login": "codecov[bot]" } },
    ])));
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn missing_codecov_status_is_drift() {
    let report = run_codecov(codecov_statuses(json!([])));
    assert_eq!(
        report.to_string(),
        indoc! {r#"
            drift: required_check codecov/patch from codecov on PRs into main
              expected: "reported on one of the last 10 PR heads"
              actual:   "not reported"
        "#}
    );
}

#[test]
fn status_from_another_creator_does_not_count() {
    let report = run_codecov(codecov_statuses(json!([
        { "context": "codecov/patch", "state": "success", "creator": { "login": "someone" } },
    ])));
    let names: Vec<&str> = report
        .items
        .iter()
        .map(|drift| drift.name.as_str())
        .collect();
    assert_eq!(names, ["codecov/patch from codecov on PRs into main"]);
}

#[test]
fn status_without_a_creator_counts_from_any_source() {
    let report = run_codecov(codecov_statuses(json!([
        { "context": "codecov/patch", "state": "success", "creator": null },
    ])));
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
}

#[test]
fn forbidden_commit_statuses_are_unverified() {
    let report = run_codecov(
        codecov_repository()
            .with_api_response(
                path("/commits/pr-head/check-runs?per_page=100"),
                json!({ "check_runs": [] }),
            )
            .with_api_status(path("/commits/pr-head/statuses?per_page=100"), 403),
    );
    assert_eq!(
        unverified(&report),
        [("commit statuses on recent PRs", "Commit statuses: read")]
    );
}

#[test]
fn forbidden_protected_branch_list_is_unverified() {
    let report =
        run(matching_repository()
            .with_api_status(path("/branches?protected=true&per_page=100"), 403));
    assert_eq!(
        unverified(&report),
        [("classic branch protection", "Administration: read")]
    );
}

#[test]
fn forbidden_branch_protection_detail_is_unverified() {
    let report = run(matching_repository().with_api_status(path("/branches/main/protection"), 403));
    assert_eq!(
        unverified(&report),
        [("classic protection on main", "Administration: read")]
    );
}
