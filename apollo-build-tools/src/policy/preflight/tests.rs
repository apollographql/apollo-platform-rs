use super::{Findings, findings, preflight_findings, release_preflight};
use crate::policy::{Api, RepositoryFile};
use crate::services::{
    Context, FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
};
use crate::support::refusal::Refusal;
use indoc::indoc;
use serde_json::{Value, json};

const FILE: &str = indoc! {r#"
    version = 1

    [actors.release-app]
    login = "apollo-marvin[bot]"

    [policy.settings]
    squash_merge_commit_message = "COMMIT_MESSAGES"

    [policy.variables]
    RELEASE_BOT_LOGIN = { actor = "release-app" }
"#};

const REPO: &str = "repos/acme/widgets";
const RELEASE_BRANCH: &str = "release/jolly-farmer";

fn path(suffix: &str) -> String {
    format!("{REPO}{suffix}")
}

fn squash_only() -> Value {
    json!([{ "type": "pull_request", "parameters": { "allowed_merge_methods": ["squash"] } }])
}

/// A repository with `settings` whose trunk and release branch rules allow squash only.
fn repository(settings: Value) -> FakeGithubOps {
    FakeGithubOps::new()
        .with_api_response(REPO, settings)
        .with_api_response(path("/rules/branches/main"), squash_only())
        .with_api_response(
            path(&format!("/rules/branches/{RELEASE_BRANCH}")),
            squash_only(),
        )
        .with_api_response(path("/rulesets?per_page=100"), json!([]))
        .with_api_response(path("/branches?protected=true&per_page=100"), json!([]))
        .with_api_response(
            path("/actions/variables/RELEASE_BOT_LOGIN"),
            json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
        )
        .with_api_response(path("/pulls?state=all&per_page=100"), json!([]))
}

fn release_ready() -> Value {
    json!({
        "default_branch": "main",
        "allow_merge_commit": false,
        "allow_rebase_merge": false,
        "squash_merge_commit_title": "PR_TITLE",
        "squash_merge_commit_message": "COMMIT_MESSAGES",
    })
}

fn run(github: &FakeGithubOps) -> Findings {
    let file = RepositoryFile::parse(FILE).unwrap();
    findings(&file, &Api::new(github, "acme/widgets"), RELEASE_BRANCH).unwrap()
}

#[test]
fn release_ready_repository_passes() {
    assert_eq!(run(&repository(release_ready())), Findings::default());
}

#[test]
fn merge_commits_allowed_refuses_even_when_the_file_omits_the_setting() {
    let mut settings = release_ready();
    settings["allow_merge_commit"] = json!(true);

    let findings = run(&repository(settings));
    assert_eq!(
        findings.refusals,
        ["setting allow_merge_commit is true, and releases need false"]
    );
}

#[test]
fn release_branch_rules_allowing_merge_commits_refuse() {
    let github = repository(release_ready()).with_api_response(
        path(&format!("/rules/branches/{RELEASE_BRANCH}")),
        json!([{ "type": "pull_request", "parameters": {
            "allowed_merge_methods": ["merge", "squash"],
        } }]),
    );

    assert_eq!(
        run(&github).refusals,
        [
            "pull requests into release/jolly-farmer may be merged with merge, and releases need squash only"
        ]
    );
}

#[test]
fn a_rule_without_merge_methods_allows_every_method() {
    let github = repository(release_ready()).with_api_response(
        path("/rules/branches/main"),
        json!([{ "type": "pull_request", "parameters": { "required_approving_review_count": 1 } }]),
    );

    assert_eq!(
        run(&github).refusals,
        [
            "pull requests into main may be merged with merge or rebase, and releases need squash only"
        ]
    );
}

#[test]
fn each_rulesets_merge_methods_narrow_the_others() {
    let github = repository(release_ready()).with_api_response(
        path("/rules/branches/main"),
        json!([
            { "type": "pull_request", "parameters": { "allowed_merge_methods": ["merge", "squash"] } },
            { "type": "pull_request", "parameters": { "allowed_merge_methods": ["squash"] } },
        ]),
    );

    assert!(run(&github).refusals.is_empty());
}

#[test]
fn rules_other_than_pull_request_leave_merge_methods_alone() {
    let github = repository(release_ready()).with_api_response(
        path("/rules/branches/main"),
        json!([
            { "type": "deletion" },
            { "type": "pull_request", "parameters": { "allowed_merge_methods": ["squash"] } },
        ]),
    );

    assert!(run(&github).refusals.is_empty());
}

#[test]
fn branch_rules_the_token_cant_read_are_a_warning() {
    let github = repository(release_ready())
        .with_api_status(path(&format!("/rules/branches/{RELEASE_BRANCH}")), 404);

    assert_eq!(
        run(&github),
        Findings {
            refusals: vec![],
            warnings: vec!["can't read the rules for release/jolly-farmer".into()],
        }
    );
}

#[test]
fn unreadable_repository_is_an_error() {
    let github = FakeGithubOps::new().with_api_status(REPO, 404);
    let file = RepositoryFile::parse(FILE).unwrap();

    let error = findings(&file, &Api::new(&github, "acme/widgets"), RELEASE_BRANCH)
        .unwrap_err()
        .to_string();
    assert!(error.starts_with("Can't read the repository"), "{error}");
}

#[test]
fn contract_setting_the_token_cant_read_is_a_warning() {
    let mut settings = release_ready();
    settings
        .as_object_mut()
        .unwrap()
        .remove("squash_merge_commit_title");

    let github = repository(settings)
        .with_graphql_response("RepositoryMergeSettings", json!({ "repository": null }));

    assert_eq!(
        run(&github),
        Findings {
            refusals: vec![],
            warnings: vec![
                "can't read setting squash_merge_commit_title (needs Contents: write)".into()
            ],
        }
    );
}

#[test]
fn other_drift_and_unreadable_items_are_warnings() {
    let mut settings = release_ready();
    settings["squash_merge_commit_message"] = json!("BLANK");
    let github =
        repository(settings).with_api_status(path("/actions/variables/RELEASE_BOT_LOGIN"), 403);

    assert_eq!(
        run(&github),
        Findings {
            refusals: vec![],
            warnings: vec![
                "the repository's GitHub rules differ from .build-tools/config.toml in 1 item; run `apollo-build-tools policy check` to see them".into(),
                "1 item of the repository's GitHub rules couldn't be read with this token".into(),
            ],
        }
    );
}

#[test]
fn drift_summary_counts_several_items() {
    let mut settings = release_ready();
    settings["squash_merge_commit_message"] = json!("BLANK");
    let github = repository(settings).with_api_response(
        path("/actions/variables/RELEASE_BOT_LOGIN"),
        json!({ "name": "RELEASE_BOT_LOGIN", "value": "someone-else[bot]" }),
    );

    assert_eq!(
        run(&github).warnings,
        [
            "the repository's GitHub rules differ from .build-tools/config.toml in 2 items; run `apollo-build-tools policy check` to see them"
        ]
    );
}

fn context(github: FakeGithubOps, files: Vec<(&str, &str)>) -> Context {
    Context::test_with_all_fakes(
        FakeGitOps::new(),
        FakeCargoOps::new(),
        github,
        FakeFileOps::with_files(files),
        FakeMetadataOps::new(),
        FakeSemverOps::new(),
    )
    .with_github_repo("acme/widgets")
}

#[test]
fn refusal_is_policy_drift() {
    let mut settings = release_ready();
    settings["allow_rebase_merge"] = json!(true);
    let ctx = context(
        repository(settings),
        vec![("/test/workspace/.build-tools/config.toml", FILE)],
    );

    let error = release_preflight(&ctx, RELEASE_BRANCH).unwrap_err();
    let refusal = error.downcast_ref::<Refusal>().expect("a refusal");
    assert_eq!(refusal.code(), "policy_drift");
}

#[test]
fn missing_config_file_skips_the_preflight() {
    let ctx = context(FakeGithubOps::new(), vec![]);

    assert_eq!(
        preflight_findings(&ctx, RELEASE_BRANCH).unwrap().warnings,
        [".build-tools/config.toml not found, so the repository's merge settings weren't checked"]
    );
    release_preflight(&ctx, RELEASE_BRANCH).unwrap();
}

#[test]
fn config_file_without_policy_skips_the_preflight() {
    let actors_only = FILE.split("[policy.settings]").next().unwrap();
    let ctx = context(
        FakeGithubOps::new(),
        vec![("/test/workspace/.build-tools/config.toml", actors_only)],
    );

    assert_eq!(
        preflight_findings(&ctx, RELEASE_BRANCH).unwrap(),
        Findings {
            refusals: vec![],
            warnings: vec![
                ".build-tools/config.toml has no [policy] section, so the repository's merge settings weren't checked".into()
            ],
        }
    );
    release_preflight(&ctx, RELEASE_BRANCH).unwrap();
}

#[test]
fn leftover_repository_toml_still_errors() {
    let ctx = context(
        FakeGithubOps::new(),
        vec![("/test/workspace/build/build-tools/repository.toml", FILE)],
    );

    let error = release_preflight(&ctx, RELEASE_BRANCH)
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("build/build-tools/repository.toml is no longer read; its settings belong in .build-tools/config.toml."),
        "{error}"
    );
}
