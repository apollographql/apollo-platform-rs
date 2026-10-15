//! The repository rules in `config.toml` and the checks on them as a whole

use crate::services::FileOps;
use miette::{IntoDiagnostic, Result, WrapErr, bail, miette};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

/// Location of the build tools' configuration, relative to the workspace root.
pub(crate) const CONFIG_FILE: &str = ".build-tools/config.toml";

/// Where the rules used to live. Its contents moved into [`CONFIG_FILE`].
const OLD_REPOSITORY_FILE: &str = "build/build-tools/repository.toml";

/// The actor that pushes release branches and tags and merges merge-back PRs.
pub(crate) const RELEASE_APP: &str = "release-app";

const TRUNK: &str = "~DEFAULT_BRANCH";

/// The merge settings release planning depends on, with the value each must
/// have whatever the file says: every PR is squash-merged with its title as the
/// commit title, the subject planning reads.
pub(crate) fn release_contract() -> [(&'static str, serde_json::Value); 3] {
    [
        ("allow_merge_commit", false.into()),
        ("allow_rebase_merge", false.into()),
        ("squash_merge_commit_title", "PR_TITLE".into()),
    ]
}

/// The trunk's name, which rulesets must spell [`TRUNK`] so the trunk checks apply.
const TRUNK_NAME: &str = "main";

/// The declared repository rules: the top-level actors and the `[policy]` table.
#[derive(Debug, Deserialize)]
#[serde(from = "ConfigFile")]
pub(crate) struct RepositoryFile {
    version: u32,
    /// Whether the file has a `[policy]` table at all.
    has_policy: bool,
    pub settings: Settings,
    pub actors: BTreeMap<String, Actor>,
    pub checks: BTreeMap<String, CheckGroup>,
    pub rulesets: Vec<RulesetDecl>,
}

/// `config.toml` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigFile {
    version: u32,
    #[serde(default)]
    actors: BTreeMap<String, Actor>,
    policy: Option<Policy>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy {
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    checks: BTreeMap<String, CheckGroup>,
    #[serde(default, rename = "ruleset")]
    rulesets: Vec<RulesetDecl>,
}

impl From<ConfigFile> for RepositoryFile {
    fn from(file: ConfigFile) -> Self {
        let ConfigFile {
            version,
            actors,
            policy,
        } = file;
        let has_policy = policy.is_some();
        let policy = policy.unwrap_or_default();
        Self {
            version,
            has_policy,
            settings: policy.settings,
            actors,
            checks: policy.checks,
            rulesets: policy.rulesets,
        }
    }
}

/// Repository merge settings, with GitHub's names. Omitted keys are unmanaged.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Settings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_squash_merge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_merge_commit: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_rebase_merge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_auto_merge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delete_branch_on_merge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allow_update_branch: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squash_merge_commit_title: Option<SquashTitle>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squash_merge_commit_message: Option<SquashMessage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum SquashTitle {
    PrTitle,
    CommitOrPrTitle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum SquashMessage {
    PrBody,
    CommitMessages,
    Blank,
}

/// An account the rules refer to by name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Actor {
    pub login: Option<String>,
    pub bypass: Option<BypassActor>,
}

/// How a ruleset's bypass list names an actor.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BypassTable")]
pub(crate) enum BypassActor {
    /// An app by slug. With `id`, its app ID is taken as given and never looked
    /// up, which a private app needs.
    App {
        slug: String,
        id: Option<u64>,
    },
    /// `<org>/<team slug>`
    Team(String),
    Role(String),
    User(String),
}

/// A `bypass` table as written: one of `app`, `team`, `role` or `user`, and
/// `id` with `app`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BypassTable {
    app: Option<String>,
    team: Option<String>,
    role: Option<String>,
    user: Option<String>,
    id: Option<u64>,
}

impl TryFrom<BypassTable> for BypassActor {
    type Error = &'static str;

    fn try_from(table: BypassTable) -> Result<Self, Self::Error> {
        let BypassTable {
            app,
            team,
            role,
            user,
            id,
        } = table;
        if id.is_some() && app.is_none() {
            return Err("bypass.id applies to an app only");
        }
        match (app, team, role, user) {
            (Some(slug), None, None, None) => Ok(Self::App { slug, id }),
            (None, Some(team), None, None) => Ok(Self::Team(team)),
            (None, None, Some(role), None) => Ok(Self::Role(role)),
            (None, None, None, Some(user)) => Ok(Self::User(user)),
            _ => Err("bypass sets exactly one of app, team, role or user"),
        }
    }
}

impl fmt::Display for BypassActor {
    /// As the file writes it, for example `team "apollographql/runtime-readiness"`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (kind, name) = match self {
            Self::App { slug, .. } => ("app", slug),
            Self::Team(name) => ("team", name),
            Self::Role(name) => ("role", name),
            Self::User(name) => ("user", name),
        };
        write!(f, "{kind} \"{name}\"")
    }
}

/// Check names that must be reported, as check runs or commit statuses,
/// optionally only by one app.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CheckGroup {
    pub app: Option<String>,
    pub names: Vec<String>,
}

/// One GitHub repository ruleset, matched to the live one by name.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RulesetDecl {
    pub name: String,
    pub branches: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub exclude: Vec<String>,
    pub merge_methods: Option<Vec<MergeMethod>>,
    pub required_approvals: Option<u8>,
    #[serde(default)]
    pub dismiss_stale_reviews: bool,
    /// Check group names. The file may write one name as a plain string.
    #[serde(default, deserialize_with = "one_or_many")]
    pub required_checks: Vec<String>,
    #[serde(default)]
    pub linear_history: bool,
    #[serde(default)]
    pub block_force_push: bool,
    #[serde(default)]
    pub block_deletion: bool,
    #[serde(default)]
    pub restrict_creation: bool,
    #[serde(default)]
    pub restrict_updates: bool,
    #[serde(default)]
    pub bypass: Vec<BypassEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MergeMethod {
    Squash,
    Merge,
    Rebase,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BypassEntry {
    pub actor: String,
    pub mode: BypassMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BypassMode {
    Always,
    PullRequest,
    Exempt,
}

impl RulesetDecl {
    /// The branch or tag patterns, whichever the ruleset targets.
    pub(crate) fn patterns(&self) -> &[String] {
        self.branches
            .as_deref()
            .or(self.tags.as_deref())
            .unwrap_or_default()
    }

    /// GitHub's name for what the ruleset targets: `"branch"` or `"tag"`.
    pub(crate) fn target(&self) -> &'static str {
        if self.tags.is_some() { "tag" } else { "branch" }
    }

    /// The flags, in the order of [`FLAG_RULES`](super::ruleset::FLAG_RULES).
    pub(crate) fn flags(&self) -> [bool; 5] {
        [
            self.linear_history,
            self.block_force_push,
            self.block_deletion,
            self.restrict_creation,
            self.restrict_updates,
        ]
    }

    /// Branch patterns without GitHub's optional `refs/heads/` prefix.
    fn branch_patterns(&self) -> impl Iterator<Item = &str> {
        self.branches
            .iter()
            .flatten()
            .map(|pattern| pattern.strip_prefix("refs/heads/").unwrap_or(pattern))
    }

    fn targets_trunk(&self) -> bool {
        self.branch_patterns()
            .any(|pattern| pattern == TRUNK || matches_every_branch(pattern))
    }

    fn targets_release_branches(&self) -> bool {
        self.branch_patterns()
            .any(|pattern| pattern.starts_with("release/") || matches_every_branch(pattern))
    }
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(deserializer)? {
        OneOrMany::One(name) => vec![name],
        OneOrMany::Many(names) => names,
    })
}

/// `~ALL`, or a pattern of only wildcards such as `*` or `**`.
fn matches_every_branch(pattern: &str) -> bool {
    pattern == "~ALL" || (!pattern.is_empty() && pattern.chars().all(|c| c == '*'))
}

impl RepositoryFile {
    /// Read and validate the rules in `.build-tools/config.toml`.
    ///
    /// # Errors
    ///
    /// When `build/build-tools/repository.toml` still exists, or the file is
    /// missing, has no `[policy]` table, isn't valid TOML for the schema, or
    /// breaks a rule on the file as a whole.
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Self> {
        if fs.exists(&workspace_root.join(OLD_REPOSITORY_FILE)) {
            bail!(
                "{OLD_REPOSITORY_FILE} is no longer read. Move its contents into {CONFIG_FILE}: keep [actors.*] at the top level, and put the rest under [policy] as [policy.settings], [policy.checks.<group>] and [[policy.ruleset]]. Then delete {OLD_REPOSITORY_FILE}."
            );
        }
        let path = workspace_root.join(CONFIG_FILE);
        if !fs.exists(&path) {
            bail!(
                "{CONFIG_FILE} not found. Create it to declare the repository's GitHub rules; see the build-tools specification for its format. `policy check` compares the live rules against it."
            );
        }
        let file =
            Self::parse(&fs.read(&path)?).wrap_err_with(|| format!("Invalid {CONFIG_FILE}"))?;
        if !file.has_policy {
            bail!(
                "{CONFIG_FILE} has no [policy] section. Add one to declare the repository's GitHub rules; see the build-tools specification for its format. `policy check` compares the live rules against it."
            );
        }
        Ok(file)
    }

    /// The rules as [`load`](Self::load) reads them, or `None` when
    /// `.build-tools/config.toml` or its `[policy]` table is missing. A file
    /// without `[policy]` isn't validated, since it may hold only other tools'
    /// configuration.
    ///
    /// # Errors
    ///
    /// When `build/build-tools/repository.toml` still exists, the file isn't
    /// valid TOML, or [`load`](Self::load) refuses a file with `[policy]`.
    pub(crate) fn load_declared(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<Self>> {
        let path = workspace_root.join(CONFIG_FILE);
        let declared = fs.exists(&path) && {
            let table: toml::Table = toml::from_str(&fs.read(&path)?)
                .into_diagnostic()
                .wrap_err_with(|| format!("Invalid {CONFIG_FILE}"))?;
            table.contains_key("policy")
        };
        if !declared && !fs.exists(&workspace_root.join(OLD_REPOSITORY_FILE)) {
            return Ok(None);
        }
        Self::load(workspace_root, fs).map(Some)
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        let deserializer = toml::Deserializer::parse(text).into_diagnostic()?;
        let file: Self = serde_path_to_error::deserialize(deserializer).map_err(|error| {
            let path = error.path().to_string();
            let error = error.into_inner();
            // The top level's path is ".", which tells the reader nothing.
            if path == "." {
                miette!("{error}")
            } else {
                miette!("{path}: {error}")
            }
        })?;
        let problems = file.problems();
        if !problems.is_empty() {
            bail!("{}", problems.join("\n"));
        }
        Ok(file)
    }

    pub(crate) fn release_app_login(&self) -> &str {
        self.actors[RELEASE_APP]
            .login
            .as_deref()
            .expect("validated on load")
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut problem = |message: String| problems.push(message);

        if self.version != 1 {
            problem(format!(
                "version {} is not supported; the supported version is 1",
                self.version
            ));
        }

        // Release planning reads squash commit titles, so a file that declares any other value
        // for a contract setting is refused.
        let settings = serde_json::to_value(&self.settings).expect("settings serialise to JSON");
        for (key, want) in release_contract() {
            if settings.get(key).is_some_and(|have| *have != want) {
                problem(format!("policy.settings.{key} must be {want}"));
            }
        }

        for (name, actor) in &self.actors {
            if !name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            {
                problem(format!(
                    "actors.{name}: names use lowercase letters, digits and hyphens"
                ));
            }
            if let Some(BypassActor::Team(team)) = &actor.bypass
                && !team.contains('/')
            {
                problem(format!(
                    "actors.{name}.bypass.team must be \"<org>/<team slug>\""
                ));
            }
        }
        if self
            .actors
            .get(RELEASE_APP)
            .is_none_or(|actor| actor.login.is_none())
        {
            problem(format!("actors.{RELEASE_APP}.login is required"));
        }

        for (name, group) in &self.checks {
            if group.names.is_empty() {
                problem(format!("policy.checks.{name}.names must not be empty"));
            }
        }

        let mut names = BTreeSet::new();
        for ruleset in &self.rulesets {
            self.ruleset_problems(ruleset, &mut problem);
            if !names.insert(&ruleset.name) {
                problem(format!("ruleset \"{}\" is declared twice", ruleset.name));
            }
        }
        problems
    }

    fn ruleset_problems(&self, ruleset: &RulesetDecl, problem: &mut impl FnMut(String)) {
        let mut problem =
            |message: &str| problem(format!("ruleset \"{}\": {message}", ruleset.name));

        if ruleset.branches.is_some() == ruleset.tags.is_some() {
            problem("set exactly one of branches or tags");
        }
        if ruleset
            .branch_patterns()
            .any(|pattern| pattern == TRUNK_NAME)
        {
            problem(&format!(
                "\"branches\" lists \"{TRUNK_NAME}\"; write \"{TRUNK}\" instead so the trunk checks apply"
            ));
        }
        if ruleset.required_approvals.is_some_and(|n| n > 10) {
            problem("required_approvals must be between 0 and 10");
        }
        if ruleset.required_approvals.is_some() && ruleset.merge_methods.is_none() {
            problem("merge_methods is required when required_approvals is set");
        }
        for group in &ruleset.required_checks {
            if !self.checks.contains_key(group) {
                problem(&format!("required_checks names no check group \"{group}\""));
            }
        }
        for entry in &ruleset.bypass {
            match self.actors.get(&entry.actor) {
                None => problem(&format!("bypass names no actor \"{}\"", entry.actor)),
                Some(actor) if actor.bypass.is_none() => problem(&format!(
                    "bypass actor \"{}\" has no bypass table",
                    entry.actor
                )),
                Some(_) => {}
            }
            if entry.mode == BypassMode::PullRequest && ruleset.tags.is_some() {
                problem("bypass mode \"pull_request\" applies to branch rulesets only");
            }
        }

        let allows_other_methods = (ruleset.targets_trunk() || ruleset.targets_release_branches())
            && ruleset
                .merge_methods
                .iter()
                .flatten()
                .any(|method| *method != MergeMethod::Squash);
        if allows_other_methods {
            problem("only \"squash\" may be allowed on the trunk and release branches");
        }

        if ruleset.targets_trunk() {
            if !ruleset.required_checks.is_empty() && !ruleset.bypass.is_empty() {
                problem("a trunk ruleset with required_checks can't have a bypass entry");
            }
            let release_app_merges = ruleset
                .bypass
                .iter()
                .any(|entry| entry.actor == RELEASE_APP && entry.mode == BypassMode::PullRequest);
            if ruleset.required_approvals.is_some() && !release_app_merges {
                problem(
                    "a trunk ruleset with required_approvals must list release-app with mode \"pull_request\", so it can merge merge-back PRs",
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
    use indoc::indoc;

    const ACTORS: &str = indoc! {r#"
        version = 1

        [actors.release-app]
        login = "apollo-marvin[bot]"
        bypass = { app = "apollo-marvin" }

        [actors.dependency-bot]
        login = "svc-secops"
        bypass = { user = "svc-secops" }

        [policy.checks.actions]
        app = "github-actions"
        names = ["Test (linux)"]
    "#};

    fn errors(rulesets: &str) -> String {
        RepositoryFile::parse(&format!("{ACTORS}\n{rulesets}"))
            .unwrap_err()
            .to_string()
    }

    fn load(files: &[(&str, &str)]) -> Result<RepositoryFile> {
        let files = files
            .iter()
            .map(|(path, text)| (Path::new("/repo").join(path), *text));
        RepositoryFile::load(Path::new("/repo"), &FakeFileOps::with_files(files))
    }

    #[test]
    fn loads_the_committed_file() {
        let text = include_str!("../../../.build-tools/config.toml");
        let file = load(&[(CONFIG_FILE, text)]).unwrap();

        assert_eq!(file.release_app_login(), "apollo-marvin[bot]");
        assert_eq!(
            file.actors[RELEASE_APP].bypass,
            Some(BypassActor::App {
                slug: "apollo-marvin".into(),
                id: Some(2990044)
            })
        );
        let tags = file
            .rulesets
            .iter()
            .find(|ruleset| ruleset.name == "release tags")
            .unwrap();
        assert_eq!(tags.patterns(), ["*@*"]);
        let merge_gate = file
            .rulesets
            .iter()
            .find(|ruleset| ruleset.name == "trunk: merge gate")
            .unwrap();
        assert_eq!(merge_gate.required_checks, ["actions", "codecov"]);
    }

    #[test]
    fn required_checks_takes_one_group_or_a_list() {
        let parse = |required_checks: &str| {
            let text = format!(
                "{ACTORS}\n[policy.checks.codecov]\nnames = [\"codecov/patch\"]\n[[policy.ruleset]]\nname = \"gate\"\nbranches = [\"lts/**\"]\nrequired_checks = {required_checks}\n"
            );
            RepositoryFile::parse(&text)
                .unwrap()
                .rulesets
                .remove(0)
                .required_checks
        };
        assert_eq!(parse(r#""actions""#), ["actions"]);
        assert_eq!(parse(r#"["actions", "codecov"]"#), ["actions", "codecov"]);
    }

    #[test]
    fn every_listed_check_group_must_exist_and_the_trunk_list_has_no_bypass() {
        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "trunk: merge gate"
            branches = ["~DEFAULT_BRANCH"]
            required_checks = ["actions", "coverage"]
            bypass = [{ actor = "dependency-bot", mode = "exempt" }]
        "#});
        assert!(error.contains("no check group \"coverage\""), "{error}");
        assert!(
            error.contains("with required_checks can't have a bypass entry"),
            "{error}"
        );
    }

    #[test]
    fn load_says_how_to_create_a_missing_file() {
        let error = load(&[]).unwrap_err().to_string();
        assert!(error.starts_with(".build-tools/config.toml not found. Create it"));
    }

    #[test]
    fn load_requires_a_policy_section() {
        let actors_only = ACTORS.split("[policy.checks.actions]").next().unwrap();
        let error = load(&[(CONFIG_FILE, actors_only)]).unwrap_err().to_string();
        assert!(
            error.starts_with(".build-tools/config.toml has no [policy] section."),
            "{error}"
        );
    }

    #[test]
    fn load_refuses_a_leftover_repository_toml() {
        let error = load(&[
            (OLD_REPOSITORY_FILE, "version = 1\n"),
            (CONFIG_FILE, "version = 1\n"),
        ])
        .unwrap_err()
        .to_string();
        assert!(
            error.starts_with(
                "build/build-tools/repository.toml is no longer read. Move its contents into .build-tools/config.toml"
            ),
            "{error}"
        );
    }

    #[test]
    fn load_names_the_file_it_refused() {
        let error = load(&[(CONFIG_FILE, "version = 2\n")]).unwrap_err();
        let report = format!("{error:?}");
        assert!(report.contains("Invalid .build-tools/config.toml"));
        assert!(report.contains("version 2 is not supported"));
    }

    #[test]
    fn reports_every_problem_in_the_file_at_once() {
        let error = RepositoryFile::parse(indoc! {r#"
            version = 1

            [policy.settings]
            allow_rebase_merge = true

            [actors.release-app]
            login = "apollo-marvin[bot]"

            [actors.Release_Bot]
            bypass = { team = "release-bots" }

            [policy.checks.none]
            names = []

            [[policy.ruleset]]
            name = "both"
            branches = ["lts/**"]
            tags = ["*@*"]
            required_approvals = 11
            bypass = [{ actor = "release-app", mode = "always" }]

            [[policy.ruleset]]
            name = "both"
            branches = ["lts/**"]
        "#})
        .unwrap_err()
        .to_string();

        for expected in [
            "policy.settings.allow_rebase_merge must be false",
            "actors.Release_Bot: names use lowercase letters, digits and hyphens",
            "actors.Release_Bot.bypass.team must be \"<org>/<team slug>\"",
            "policy.checks.none.names must not be empty",
            "ruleset \"both\": set exactly one of branches or tags",
            "ruleset \"both\": required_approvals must be between 0 and 10",
            "ruleset \"both\": merge_methods is required when required_approvals is set",
            "ruleset \"both\": bypass actor \"release-app\" has no bypass table",
            "ruleset \"both\" is declared twice",
        ] {
            assert!(
                error.contains(expected),
                "missing {expected:?} in:\n{error}"
            );
        }
    }

    #[test]
    fn rejects_unknown_keys_and_names_their_path() {
        let error = RepositoryFile::parse("version = 1\n[policy.settings]\nallow_squash = true\n")
            .unwrap_err();
        let error = error.to_string();
        assert!(
            error.starts_with("policy.settings.allow_squash: "),
            "{error}"
        );
        assert!(error.contains("unknown field `allow_squash`"), "{error}");

        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "long-lived lines"
            branches = ["lts/**"]

            [[policy.ruleset]]
            name = "release tags"
            tags = ["*@*"]
            foo = true
        "#});
        assert!(error.starts_with("policy.ruleset[1].foo: "), "{error}");
    }

    #[test]
    fn rejects_settings_the_release_tooling_depends_on() {
        let error = RepositoryFile::parse(&format!(
            "{ACTORS}\n[policy.settings]\nallow_merge_commit = true\nsquash_merge_commit_title = \"COMMIT_OR_PR_TITLE\"\n"
        ))
        .unwrap_err()
        .to_string();
        assert!(error.contains("allow_merge_commit must be false"));
        assert!(error.contains("squash_merge_commit_title must be \"PR_TITLE\""));
    }

    #[test]
    fn requires_release_app_login() {
        let error = RepositoryFile::parse("version = 1\n")
            .unwrap_err()
            .to_string();
        assert!(error.contains("actors.release-app.login is required"));
    }

    #[test]
    fn trunk_review_must_let_the_release_app_merge() {
        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "trunk: review"
            branches = ["~DEFAULT_BRANCH"]
            merge_methods = ["squash"]
            required_approvals = 1
            bypass = [{ actor = "dependency-bot", mode = "exempt" }]
        "#});
        assert!(error.contains("must list release-app with mode \"pull_request\""));
    }

    #[test]
    fn trunk_checks_have_no_bypass() {
        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "trunk: merge gate"
            branches = ["~DEFAULT_BRANCH"]
            merge_methods = ["squash", "merge"]
            required_checks = "actions"
            bypass = [{ actor = "dependency-bot", mode = "exempt" }]
        "#});
        assert!(error.contains("with required_checks can't have a bypass entry"));
        assert!(error.contains("only \"squash\" may be allowed"));
    }

    #[test]
    fn rejects_the_trunk_by_name() {
        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "trunk: merge gate"
            branches = ["main"]
            merge_methods = ["squash"]
            required_checks = "actions"
        "#});
        assert!(error.contains("\"branches\" lists \"main\"; write \"~DEFAULT_BRANCH\" instead"));
    }

    #[test]
    fn catch_all_patterns_get_the_trunk_and_release_checks() {
        for pattern in ["~ALL", "**", "refs/heads/*"] {
            let error = errors(&format!(
                indoc! {r#"
                    [[policy.ruleset]]
                    name = "everything"
                    branches = ["{}"]
                    merge_methods = ["squash", "merge"]
                    required_checks = "actions"
                    required_approvals = 1
                    bypass = [{{ actor = "dependency-bot", mode = "exempt" }}]
                "#},
                pattern
            ));
            assert!(
                error.contains("only \"squash\" may be allowed"),
                "{pattern}: {error}"
            );
            assert!(
                error.contains("can't have a bypass entry"),
                "{pattern}: {error}"
            );
            assert!(
                error.contains("must list release-app"),
                "{pattern}: {error}"
            );
        }
    }

    #[test]
    fn rejects_references_to_undeclared_names() {
        let error = errors(indoc! {r#"
            [[policy.ruleset]]
            name = "release tags"
            tags = ["*@*"]
            required_checks = "missing"
            bypass = [{ actor = "nobody", mode = "pull_request" }]
        "#});
        assert!(error.contains("no check group \"missing\""));
        assert!(error.contains("no actor \"nobody\""));
        assert!(error.contains("applies to branch rulesets only"));
    }

    #[test]
    fn bypass_takes_an_app_id_and_exactly_one_kind() {
        let actor = |bypass: &str| {
            let text = format!(
                "version = 1\n[actors.release-app]\nlogin = \"r[bot]\"\nbypass = {bypass}\n"
            );
            RepositoryFile::parse(&text)
                .map(|mut file| file.actors.remove(RELEASE_APP).unwrap().bypass)
        };
        assert_eq!(
            actor(r#"{ app = "apollo-marvin", id = 2990044 }"#).unwrap(),
            Some(BypassActor::App {
                slug: "apollo-marvin".into(),
                id: Some(2990044)
            })
        );
        for (bypass, error) in [
            (
                r#"{ user = "svc-secops", id = 1 }"#,
                "bypass.id applies to an app only",
            ),
            (
                r#"{ app = "apollo-marvin", user = "svc-secops" }"#,
                "bypass sets exactly one of app, team, role or user",
            ),
            ("{}", "bypass sets exactly one of app, team, role or user"),
        ] {
            let report = format!("{:?}", actor(bypass).unwrap_err());
            assert!(report.contains(error), "{bypass}: {report}");
        }
    }

    #[test]
    fn bypass_actor_display_formats_by_kind() {
        assert_eq!(
            BypassActor::App {
                slug: "apollo-marvin".into(),
                id: None
            }
            .to_string(),
            r#"app "apollo-marvin""#
        );
        assert_eq!(
            BypassActor::Team("acme/maintainers".into()).to_string(),
            r#"team "acme/maintainers""#
        );
        assert_eq!(
            BypassActor::Role("admin".into()).to_string(),
            r#"role "admin""#
        );
        assert_eq!(
            BypassActor::User("svc-secops".into()).to_string(),
            r#"user "svc-secops""#
        );
    }
}
