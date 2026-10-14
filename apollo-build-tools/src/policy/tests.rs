use super::report::DriftKind;
use super::{Api, Outcome, Report, RepositoryFile, check};
use crate::services::FakeGithubOps;
use indoc::indoc;
use serde_json::json;

const FILE: &str = indoc! {r#"
    version = 1

    [settings]
    allow_merge_commit = false
    squash_merge_commit_title = "PR_TITLE"

    [actors.release-app]
    login = "apollo-marvin[bot]"
"#};

const REPO: &str = "repos/acme/widgets";
const RELEASE_BOT_LOGIN: &str = "repos/acme/widgets/actions/variables/RELEASE_BOT_LOGIN";

/// A repository that matches `FILE`.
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
        .with_api_response(
            RELEASE_BOT_LOGIN,
            json!({ "name": "RELEASE_BOT_LOGIN", "value": "apollo-marvin[bot]" }),
        )
}

fn run(github: FakeGithubOps) -> Report {
    let file = RepositoryFile::parse(FILE).unwrap();
    check(&file, &Api::new(&github, "acme/widgets")).unwrap()
}

#[test]
fn matching_repository_is_clean() {
    let report = run(matching_repository());
    assert_eq!(report.outcome(), Outcome::Clean, "{report}");
    assert_eq!(
        report.to_string(),
        "The repository matches repository.toml.\n"
    );
    assert_eq!(
        report.to_json(),
        json!({"result": "clean", "items": [], "unverified": []})
    );
}

#[test]
fn merge_commits_allowed_is_critical_drift() {
    let report = run(matching_repository().with_api_response(
        REPO,
        json!({
            "default_branch": "main",
            "allow_merge_commit": true,
            "squash_merge_commit_title": "PR_TITLE",
        }),
    ));
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].name, "allow_merge_commit");
    assert!(report.items[0].critical);
    assert!(
        report
            .to_string()
            .starts_with("drift (critical): setting allow_merge_commit\n"),
        "{report}"
    );
}

#[test]
fn missing_release_bot_variable_is_drift() {
    let report = run(matching_repository().with_api_status(RELEASE_BOT_LOGIN, 404));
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
fn forbidden_release_bot_variable_is_unverified() {
    let report = run(matching_repository().with_api_status(RELEASE_BOT_LOGIN, 403));
    assert!(report.items.is_empty(), "{report}");
    assert_eq!(report.unverified.len(), 1);
    assert_eq!(report.unverified[0].item, "variable RELEASE_BOT_LOGIN");
    assert_eq!(report.unverified[0].permission, "Variables: read");
    assert_eq!(
        report.to_string(),
        "unverified: variable RELEASE_BOT_LOGIN (needs Variables: read)\n"
    );
    assert_eq!(
        report.to_json(),
        json!({
            "result": "partial",
            "items": [],
            "unverified": [{"item": "variable RELEASE_BOT_LOGIN", "permission": "Variables: read"}],
        })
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
        let github = matching_repository().with_api_error(RELEASE_BOT_LOGIN, status, message);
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
fn hidden_settings_are_unverified_not_clean() {
    let report =
        run(matching_repository().with_api_response(REPO, json!({ "default_branch": "main" })));
    assert_eq!(report.outcome(), Outcome::Partial);
    let items: Vec<&str> = report.unverified.iter().map(|u| u.item.as_str()).collect();
    assert_eq!(
        items,
        [
            "setting allow_merge_commit",
            "setting squash_merge_commit_title"
        ]
    );
}
