//! The repository rules in `config.toml` and the checks on them as a whole

use crate::services::FileOps;
use crate::support::config::{CONFIG_FILE, Config};
use miette::{Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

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

/// The declared repository rules: the top-level actors and the `[policy]` table.
#[derive(Debug)]
pub(crate) struct RepositoryFile {
    /// Whether the file has a `[policy]` table at all.
    has_policy: bool,
    pub settings: Settings,
    pub actors: BTreeMap<String, Actor>,
    pub checks: BTreeMap<String, CheckGroup>,
    pub rulesets: Vec<RulesetDecl>,
    variables: BTreeMap<String, Variable>,
}

/// The `[policy]` table as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policy {
    #[serde(default)]
    settings: Settings,
    #[serde(default)]
    checks: BTreeMap<String, CheckGroup>,
    #[serde(default, rename = "ruleset")]
    rulesets: Vec<RulesetDecl>,
    #[serde(default)]
    variables: BTreeMap<String, Variable>,
}

impl From<Config> for RepositoryFile {
    fn from(config: Config) -> Self {
        let Config { actors, policy, .. } = config;
        let has_policy = policy.is_some();
        let policy = policy.unwrap_or_default();
        Self {
            has_policy,
            settings: policy.settings,
            actors,
            checks: policy.checks,
            rulesets: policy.rulesets,
            variables: policy.variables,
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

/// The value of a repository Actions variable in `[policy.variables]`.
#[derive(Debug, Deserialize)]
#[serde(untagged, expecting = "a string, or { actor = \"<actor name>\" }")]
enum Variable {
    Text(String),
    /// The `login` of the named actor.
    Actor(ActorLogin),
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActorLogin {
    actor: String,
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
    /// When [`Config::load`] refuses the file, or the file is missing or has no
    /// `[policy]` table.
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Self> {
        let Some(config) = Config::load(workspace_root, fs)? else {
            bail!(
                "{CONFIG_FILE} not found. Create it to declare the repository's GitHub rules; see the build-tools specification for its format. `policy check` compares the live rules against it."
            );
        };
        let file = Self::from(config);
        if !file.has_policy {
            bail!(
                "{CONFIG_FILE} has no [policy] section. Add one to declare the repository's GitHub rules; see the build-tools specification for its format. `policy check` compares the live rules against it."
            );
        }
        Ok(file)
    }

    /// The rules as [`load`](Self::load) reads them, or `None` when
    /// `.build-tools/config.toml` or its `[policy]` table is missing. The rules
    /// in a file without `[policy]` aren't checked, since it may hold only the
    /// release settings.
    ///
    /// # Errors
    ///
    /// When [`Config::load`] refuses the file.
    pub(crate) fn load_declared(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<Self>> {
        match Config::load(workspace_root, fs)? {
            Some(config) if config.policy.is_some() => Ok(Some(Self::from(config))),
            _ => Ok(None),
        }
    }

    #[cfg(test)]
    pub(crate) fn parse(text: &str) -> Result<Self> {
        Config::parse(text).map(Self::from)
    }

    /// Each repository Actions variable `[policy.variables]` declares, by name,
    /// with the value it must have.
    pub(crate) fn variables(&self) -> impl Iterator<Item = (&str, &str)> {
        self.variables.iter().map(|(name, value)| {
            let value = match value {
                Variable::Text(text) => text,
                Variable::Actor(ActorLogin { actor }) => self.actors[actor]
                    .login
                    .as_deref()
                    .expect("validated on load"),
            };
            (name.as_str(), value)
        })
    }
}

/// Whether GitHub accepts `name` for an Actions variable: letters, digits and
/// underscores, not starting with a digit or `GITHUB_`.
fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.to_ascii_uppercase().starts_with("GITHUB_")
}

impl Policy {
    /// Problems with the rules taken together, such as a bypass that names an undeclared
    /// actor or a ruleset declared twice. `actors` are the file's top-level actors, and
    /// `trunk` is its name, which rulesets must spell [`TRUNK`] so the trunk checks apply.
    pub(crate) fn problems(&self, actors: &BTreeMap<String, Actor>, trunk: &str) -> Vec<String> {
        let mut problems = Vec::new();
        let mut problem = |message: String| problems.push(message);

        // Release planning reads squash commit titles, so a file that declares any other value
        // for a contract setting is refused.
        let settings = serde_json::to_value(&self.settings).expect("settings serialise to JSON");
        for (key, want) in release_contract() {
            if settings.get(key).is_some_and(|have| *have != want) {
                problem(format!("policy.settings.{key} must be {want}"));
            }
        }

        for (name, actor) in actors {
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
        if actors
            .get(RELEASE_APP)
            .is_none_or(|actor| actor.login.is_none())
        {
            problem(format!("actors.{RELEASE_APP}.login is required"));
        }

        // GitHub stores variable names in upper case, so names differing only in case clash.
        let mut variable_names = BTreeSet::new();
        for (name, value) in &self.variables {
            if !is_variable_name(name) {
                problem(format!(
                    "policy.variables.{name}: names use letters, digits and underscores, and can't start with a digit or GITHUB_"
                ));
            }
            if !variable_names.insert(name.to_ascii_uppercase()) {
                problem(format!(
                    "policy.variables.{name}: another variable has the same name in a different case"
                ));
            }
            match value {
                Variable::Text(text) if text.is_empty() => {
                    problem(format!("policy.variables.{name} must not be empty"));
                }
                Variable::Text(_) => {}
                Variable::Actor(ActorLogin { actor }) => match actors.get(actor) {
                    None => problem(format!(
                        "policy.variables.{name} names no actor \"{actor}\""
                    )),
                    Some(declared) if declared.login.is_none() => problem(format!(
                        "policy.variables.{name}: actor \"{actor}\" has no login"
                    )),
                    Some(_) => {}
                },
            }
        }

        for (name, group) in &self.checks {
            if group.names.is_empty() {
                problem(format!("policy.checks.{name}.names must not be empty"));
            }
        }

        let mut names = BTreeSet::new();
        for ruleset in &self.rulesets {
            self.ruleset_problems(ruleset, actors, trunk, &mut problem);
            if !names.insert(&ruleset.name) {
                problem(format!("ruleset \"{}\" is declared twice", ruleset.name));
            }
        }
        problems
    }

    fn ruleset_problems(
        &self,
        ruleset: &RulesetDecl,
        actors: &BTreeMap<String, Actor>,
        trunk: &str,
        problem: &mut impl FnMut(String),
    ) {
        let mut problem =
            |message: &str| problem(format!("ruleset \"{}\": {message}", ruleset.name));

        if ruleset.branches.is_some() == ruleset.tags.is_some() {
            problem("set exactly one of branches or tags");
        }
        if ruleset.branch_patterns().any(|pattern| pattern == trunk) {
            problem(&format!(
                "\"branches\" lists \"{trunk}\"; write \"{TRUNK}\" instead so the trunk checks apply"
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
            match actors.get(&entry.actor) {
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

        assert_eq!(
            file.variables().collect::<Vec<_>>(),
            [("RELEASE_BOT_LOGIN", "apollo-marvin[bot]")]
        );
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
    fn variables_take_text_or_an_actors_login() {
        let file = RepositoryFile::parse(&format!(
            "{ACTORS}\n[policy.variables]\nRELEASE_BOT_LOGIN = {{ actor = \"release-app\" }}\nREGION = \"eu\"\n"
        ))
        .unwrap();
        assert_eq!(
            file.variables().collect::<Vec<_>>(),
            [
                ("REGION", "eu"),
                ("RELEASE_BOT_LOGIN", "apollo-marvin[bot]")
            ]
        );
    }

    #[test]
    fn invalid_variables_are_refused() {
        let error = RepositoryFile::parse(&format!(
            "{ACTORS}\n[actors.admins]\nbypass = {{ role = \"admin\" }}\n[policy.variables]\n\"1ST\" = \"x\"\nGITHUB_TOKEN = \"x\"\n\"BAD-NAME\" = \"x\"\nOWNER = {{ actor = \"nobody\" }}\nADMIN = {{ actor = \"admins\" }}\nEMPTY = \"\"\nREGION = \"eu\"\nregion = \"us\"\n"
        ))
        .unwrap_err()
        .to_string();
        for name in ["1ST", "GITHUB_TOKEN", "BAD-NAME"] {
            assert!(
                error.contains(&format!(
                    "policy.variables.{name}: names use letters, digits and underscores, and can't start with a digit or GITHUB_"
                )),
                "{error}"
            );
        }
        assert!(
            error.contains("policy.variables.OWNER names no actor \"nobody\""),
            "{error}"
        );
        assert!(
            error.contains("policy.variables.ADMIN: actor \"admins\" has no login"),
            "{error}"
        );
        assert!(
            error.contains("policy.variables.EMPTY must not be empty"),
            "{error}"
        );
        assert!(
            error.contains(
                "policy.variables.region: another variable has the same name in a different case"
            ),
            "{error}"
        );
    }

    #[test]
    fn requires_release_app_login() {
        let error = RepositoryFile::parse("version = 1\n[policy]\n")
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
