use super::*;
use crate::services::{
    FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
};
use indoc::indoc;

fn parse(text: &str) -> Result<ReleaseSettings> {
    Config::parse(text).map(|config| config.release_settings())
}

fn error(text: &str) -> String {
    parse(text).unwrap_err().to_string()
}

#[test]
fn test_defaults_match_the_tools_fixed_names() {
    let settings = parse("version = 1\n").unwrap();

    assert_eq!(settings.repository.github, None);
    assert_eq!(settings.branches.trunk, "main");
    assert_eq!(settings.branches.long_lived_prefix, "lts/");
    assert_eq!(settings.tags.name("my-crate", "1.2.0"), "my-crate@1.2.0");
    assert_eq!(settings.tags.glob("my-crate"), "my-crate@*");
    let rc = settings.prerelease.version(&Version::new(1, 2, 0), 1);
    assert_eq!(rc.to_string(), "1.2.0-rc.1");
    assert_eq!(settings.prerelease.first, 1);
}

#[test]
fn test_reads_every_release_setting() {
    let settings = parse(indoc! {r#"
        version = 1

        [repository]
        github = "acme/widgets"

        [branches]
        trunk = "dev"
        long_lived_prefix = "maint/"

        [tags]
        template = "v{version}-{crate}"

        [prerelease]
        identifier = "beta"
        first = 0
    "#})
    .unwrap();

    assert_eq!(settings.repository.github.as_deref(), Some("acme/widgets"));
    assert_eq!(settings.branches.trunk, "dev");
    assert_eq!(settings.branches.long_lived_prefix, "maint/");
    assert_eq!(settings.tags.name("my-crate", "1.2.0"), "v1.2.0-my-crate");
    assert_eq!(settings.tags.glob("my-crate"), "v*-my-crate");
    assert_eq!(
        settings
            .prerelease
            .version(&Version::new(1, 2, 0), 0)
            .to_string(),
        "1.2.0-beta.0"
    );
}

const CRATES: [&str; 2] = ["crate", "my-crate"];

/// Whether `tag` matches `glob`, where `*` matches any run of characters.
fn glob_matches(glob: &str, tag: &str) -> bool {
    let (before, after) = glob.split_once('*').unwrap();
    tag.len() >= before.len() + after.len() && tag.starts_with(before) && tag.ends_with(after)
}

#[test]
fn test_tags_read_the_version_back_from_their_own_crates_tags() {
    let tags = parse("version = 1\n[tags]\ntemplate = \"v{version}-{crate}\"\n")
        .unwrap()
        .tags;

    assert_eq!(
        tags.version("my-crate", "v1.2.0-my-crate", CRATES),
        Some("1.2.0")
    );
    assert_eq!(tags.version("my-crate", "v1.2.0-other", CRATES), None);
    assert_eq!(tags.version("my-crate", "my-crate@1.2.0", CRATES), None);
}

#[test]
fn test_a_crate_whose_name_ends_with_another_keeps_its_own_tags() {
    let tags = parse("version = 1\n[tags]\ntemplate = \"v{version}-{crate}\"\n")
        .unwrap()
        .tags;
    let all = ["v1.2.0-crate", "v1.3.0-rc.1-crate", "v1.2.0-my-crate"];

    assert_eq!(tags.version("crate", "v1.2.0-my-crate", CRATES), None);
    assert_eq!(
        tags.version("my-crate", "v1.2.0-my-crate", CRATES),
        Some("1.2.0")
    );

    let versions = |krate: &str| -> Vec<&str> {
        let glob = tags.glob(krate);
        all.iter()
            .filter(|tag| glob_matches(&glob, tag))
            .filter_map(|tag| tags.version(krate, tag, CRATES))
            .collect()
    };
    assert!(glob_matches(&tags.glob("crate"), "v1.2.0-my-crate"));
    assert_eq!(versions("crate"), ["1.2.0", "1.3.0-rc.1"]);
    assert_eq!(versions("my-crate"), ["1.2.0"]);
}

#[test]
fn test_default_tags_belong_only_to_the_crate_they_name() {
    let tags = Tags::default();

    assert_eq!(tags.version("crate", "crate@1.2.0", CRATES), Some("1.2.0"));
    assert_eq!(tags.version("crate", "my-crate@1.2.0", CRATES), None);
    assert_eq!(
        tags.version("my-crate", "my-crate@1.2.0-rc.1", CRATES),
        Some("1.2.0-rc.1")
    );
    assert!(!glob_matches(&tags.glob("crate"), "my-crate@1.2.0"));
}

#[test]
fn test_prerelease_numbers_only_its_own_identifier() {
    let prerelease = Prerelease::default();

    let number = |version: &str| prerelease.number(&Version::parse(version).unwrap());
    assert_eq!(number("1.0.0-rc.3"), Some(3));
    assert_eq!(number("1.0.0-beta.3"), None);
    assert_eq!(number("1.0.0"), None);
}

#[test]
fn test_rejects_a_template_missing_a_placeholder_and_names_the_key() {
    assert_eq!(
        error("version = 1\n[tags]\ntemplate = \"v{crate}\"\n"),
        "tags.template must contain {version} exactly once"
    );
    assert_eq!(
        error("version = 1\n[tags]\ntemplate = \"{crate}-{crate}@{version}\"\n"),
        "tags.template must contain {crate} exactly once"
    );
    assert_eq!(
        error("version = 1\n[tags]\ntemplate = \"{crate} {version}\"\n"),
        "tags.template \"{crate} {version}\" doesn't make a valid tag name"
    );
}

#[test]
fn test_rejects_unknown_release_keys_and_names_their_path() {
    let unknown = error("version = 1\n[branches]\ntrunck = \"dev\"\n");
    assert!(unknown.starts_with("branches.trunck: "), "{unknown}");
    assert!(unknown.contains("unknown field `trunck`"), "{unknown}");

    let later = error("version = 1\n[ship]\nuntested_ignore = []\n");
    assert!(later.contains("unknown field `ship`"), "{later}");
}

#[test]
fn test_rejects_invalid_branches_prerelease_and_repository() {
    assert_eq!(
        error("version = 1\n[branches]\ntrunk = \"a..b\"\n"),
        "branches.trunk \"a..b\" isn't a valid branch name"
    );
    assert_eq!(
        error("version = 1\n[branches]\nlong_lived_prefix = \"lts\"\n"),
        "branches.long_lived_prefix \"lts\" must be a valid branch name prefix ending in \"/\""
    );
    assert_eq!(
        error("version = 1\n[branches]\nlong_lived_prefix = \"release/lts/\"\n"),
        "branches.long_lived_prefix \"release/lts/\" overlaps \"release/\", where releases create and delete branches"
    );
    assert_eq!(
        error("version = 1\n[prerelease]\nidentifier = \"123\"\n"),
        "prerelease.identifier \"123\" must be ASCII letters, digits and hyphens, and not only digits"
    );
    assert_eq!(
        error("version = 1\n[repository]\ngithub = \"https://github.com/acme/widgets\"\n"),
        "repository.github \"https://github.com/acme/widgets\" must be \"<owner>/<name>\""
    );
}

#[test]
fn test_policy_rulesets_must_not_name_the_configured_trunk() {
    let text = indoc! {r#"
        version = 1

        [branches]
        trunk = "dev"

        [actors.release-app]
        login = "r[bot]"
        bypass = { app = "r", id = 1 }

        [policy]

        [[policy.ruleset]]
        name = "trunk"
        branches = ["dev"]
    "#};

    assert_eq!(
        error(text),
        "ruleset \"trunk\": \"branches\" lists \"dev\"; write \"~DEFAULT_BRANCH\" instead so the trunk checks apply"
    );
}

fn context(origin: &str, config: Option<&str>) -> Context {
    let git = FakeGitOps::new().with_config("remote.origin.url", origin);
    let fs = match config {
        Some(text) => FakeFileOps::with_files([("/test/workspace/.build-tools/config.toml", text)]),
        None => FakeFileOps::new(),
    };
    Context::test_with_all_fakes(
        git,
        FakeCargoOps::new(),
        FakeGithubOps::new(),
        fs,
        FakeMetadataOps::new(),
        FakeSemverOps::new(),
    )
}

#[test]
fn test_github_repository_comes_from_the_origin_remote_by_default() {
    for origin in [
        "https://github.com/acme/widgets",
        "https://github.com/acme/widgets.git",
        "git@github.com:acme/widgets.git",
        "ssh://git@github.com/acme/widgets",
    ] {
        assert_eq!(
            github_repository(&context(origin, None)).unwrap(),
            "acme/widgets",
            "{origin}"
        );
    }
}

#[test]
fn test_github_repository_prefers_the_flag_then_the_file() {
    let config = "version = 1\n[repository]\ngithub = \"acme/from-file\"\n";

    let ctx = context("https://github.com/acme/from-origin", Some(config));
    assert_eq!(github_repository(&ctx).unwrap(), "acme/from-file");
    let ctx = ctx.with_github_repo("acme/from-flag");
    assert_eq!(github_repository(&ctx).unwrap(), "acme/from-flag");
}

#[test]
fn test_github_repository_names_the_key_when_origin_isnt_github() {
    let error = github_repository(&context("https://gitlab.com/acme/widgets", None))
        .unwrap_err()
        .to_string();

    assert_eq!(
        error,
        "The origin remote isn't a GitHub repository. Set repository.github in .build-tools/config.toml."
    );
}
