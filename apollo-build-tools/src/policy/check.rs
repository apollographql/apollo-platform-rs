//! Comparing `config.toml` with the live repository

use super::api::{
    ADMINISTRATION_READ, ActorRef, Api, CHECKS_READ, CONTENTS_WRITE, PULL_REQUESTS_READ,
    REPOSITORY_ROLES, Read, STATUSES_READ, VARIABLES_READ, actor_type, lookup_needs,
};
use super::file::{BypassActor, RELEASE_APP, RepositoryFile, RulesetDecl, release_contract};
use super::pattern::matches;
use super::report::{DriftKind, Report};
use super::request;
use super::ruleset::{self, Bypass, REQUIRED_CHECKS, Ruleset, UnresolvedBypass};
use miette::Result;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// How many of the newest PRs into a branch pattern to search. A required check
/// passes if it reported on the head of any one of them.
const RECENT_PRS: usize = 10;

/// Compare `file` with the repository `api` reads. Items the token can't read
/// are listed in the report as unverified.
///
/// # Errors
///
/// When GitHub can't be reached or answers with an error other than a missing
/// permission, the repository can't be read, or the file names a role other
/// than admin, maintain or write.
pub(crate) fn check(file: &RepositoryFile, api: &Api) -> Result<Report> {
    Ok(compare(file, api)?.report)
}

/// What [`compare`] found, with what `policy apply` needs to act on it.
pub(crate) struct Comparison {
    pub report: Report,
    /// The live repository rulesets by name.
    pub live: BTreeMap<String, LiveRuleset>,
    /// Each declared ruleset by name, as GitHub's create and update endpoints
    /// take it. A ruleset is left out when an actor or check app it names
    /// couldn't be looked up, which the report lists as unverified.
    pub requests: BTreeMap<String, Value>,
    /// The repository's default branch, which `~DEFAULT_BRANCH` stands for.
    pub default_branch: String,
}

/// A live repository ruleset.
pub(crate) struct LiveRuleset {
    pub id: u64,
    /// What it targets, `"branch"` or `"tag"`, and its include patterns, or
    /// `None` when it couldn't be read.
    pub targets: Option<(String, BTreeSet<String>)>,
}

/// Like [`check`], and also return the live rulesets' IDs and the declared
/// rulesets' request bodies.
///
/// # Errors
///
/// As for [`check`].
pub(crate) fn compare(file: &RepositoryFile, api: &Api) -> Result<Comparison> {
    let mut report = Report::default();
    let declared = serde_json::to_value(&file.settings).map_err(|e| miette::miette!(e))?;
    let declared = declared.as_object().cloned().unwrap_or_default();
    let keys: Vec<&str> = declared.keys().map(String::as_str).collect();
    let repository = api.repository(&keys)?;
    let default_branch = repository["default_branch"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let resolved = Resolved::new(file, api, &mut report)?;

    settings(&declared, &repository, &mut report);
    let live = rulesets(file, api, &resolved, &mut report)?;
    classic_protection(file, api, &default_branch, &mut report)?;
    variables(file, api, &mut report)?;
    required_checks_run(file, api, &resolved, &default_branch, &mut report)?;
    let requests = file
        .rulesets
        .iter()
        .filter_map(|decl| Some((decl.name.clone(), resolved.request(file, decl)?)))
        .collect();
    Ok(Comparison {
        report,
        live,
        requests,
        default_branch,
    })
}

/// GitHub IDs for the actors and check apps the file names, and what the token
/// needs to look up the ones it couldn't.
struct Resolved {
    actors: BTreeMap<String, ActorRef>,
    apps: BTreeMap<String, u64>,
    unread_apps: BTreeMap<String, &'static str>,
}

/// A check a ruleset requires.
struct RequiredCheck {
    name: String,
    /// The ID of the app that must report it.
    app: Option<u64>,
    /// The slug of the app that must report it, which identifies a commit status's creator.
    slug: Option<String>,
    /// How the report names it, with the app's slug.
    label: String,
}

impl Resolved {
    /// Look up every actor and check app, listing those the token can't see as unverified.
    fn new(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<Self> {
        let mut resolved = Self {
            actors: BTreeMap::new(),
            apps: BTreeMap::new(),
            unread_apps: BTreeMap::new(),
        };
        for (name, actor) in &file.actors {
            let Some(bypass) = &actor.bypass else {
                continue;
            };
            match api.resolve(bypass)? {
                Some(actor) => {
                    resolved.actors.insert(name.clone(), actor);
                }
                None => {
                    report.unverified(format!("actors.{name}: {bypass}"), lookup_needs(bypass));
                }
            }
        }
        for (group, check_group) in &file.checks {
            let Some(slug) = &check_group.app else {
                continue;
            };
            let app = BypassActor::App {
                slug: slug.clone(),
                id: None,
            };
            if !resolved.apps.contains_key(slug) && !resolved.unread_apps.contains_key(slug) {
                match api.resolve(&app)?.and_then(|app| app.id) {
                    Some(id) => {
                        resolved.apps.insert(slug.clone(), id);
                    }
                    None => {
                        resolved
                            .unread_apps
                            .insert(slug.clone(), lookup_needs(&app));
                    }
                }
            }
            if let Some(needs) = resolved.unread_apps.get(slug) {
                report.unverified(format!("policy.checks.{group}: {app}"), needs);
            }
        }
        Ok(resolved)
    }

    /// The ruleset `decl` declares.
    fn declared(&self, file: &RepositoryFile, decl: &RulesetDecl) -> Ruleset {
        let mut unread = BTreeMap::new();
        let mut bypass = Bypass::new();
        let mut unresolved = Vec::new();
        for entry in &decl.bypass {
            match self.actors.get(&entry.actor) {
                Some(actor) => {
                    bypass.insert(actor.clone(), entry.mode);
                }
                None => {
                    let actor = file.actors[&entry.actor]
                        .bypass
                        .as_ref()
                        .expect("validated on load");
                    unresolved.push(UnresolvedBypass {
                        actor: entry.actor.clone(),
                        actor_type: actor_type(actor),
                        mode: entry.mode,
                        needs: lookup_needs(actor),
                    });
                }
            }
        }
        let mut checks = BTreeSet::new();
        for group in decl.required_checks.iter().map(|name| &file.checks[name]) {
            let app = group.app.as_deref();
            if let Some(needs) = app.and_then(|slug| self.unread_apps.get(slug)) {
                unread.insert(REQUIRED_CHECKS, *needs);
            }
            checks.extend(
                group
                    .names
                    .iter()
                    .map(|name| ruleset::check_label(name, app)),
            );
        }
        Ruleset {
            fields: ruleset::declared_fields(decl, &checks),
            bypass,
            unresolved,
            unread,
            hidden_bypass: None,
        }
    }

    /// The checks `decl` requires. A check's app is `None` when the file sets
    /// none or it couldn't be resolved.
    fn checks(&self, file: &RepositoryFile, decl: &RulesetDecl) -> Vec<RequiredCheck> {
        decl.required_checks
            .iter()
            .map(|name| &file.checks[name])
            .flat_map(|group| {
                let slug = group.app.as_deref();
                let app = slug.and_then(|slug| self.apps.get(slug).copied());
                group.names.iter().map(move |name| RequiredCheck {
                    name: name.clone(),
                    app,
                    slug: slug.map(str::to_string),
                    label: ruleset::check_label(name, slug),
                })
            })
            .collect()
    }

    /// The request body that creates or updates `decl`, or `None` when an
    /// actor or check app it names couldn't be looked up.
    fn request(&self, file: &RepositoryFile, decl: &RulesetDecl) -> Option<Value> {
        let mut bypass = Bypass::new();
        for entry in &decl.bypass {
            bypass.insert(self.actors.get(&entry.actor)?.clone(), entry.mode);
        }
        let mut checks = Vec::new();
        for group in decl.required_checks.iter().map(|name| &file.checks[name]) {
            let app = match &group.app {
                Some(slug) => Some(*self.apps.get(slug)?),
                None => None,
            };
            checks.extend(group.names.iter().map(|name| (name.clone(), app)));
        }
        Some(request::ruleset(decl, &bypass, &checks))
    }

    /// The live ruleset `id`, or `None` after listing it as unverified when the token can't read it.
    fn live(&self, api: &Api, name: &str, id: u64, report: &mut Report) -> Result<Option<Ruleset>> {
        let Read::Found(detail) = api.repo(&format!("/rulesets/{id}"))? else {
            report.unverified(format!("ruleset \"{name}\""), ADMINISTRATION_READ);
            return Ok(None);
        };
        Ok(Some(ruleset::live(&detail, |id| match self.app_slug(id) {
            Some(slug) => slug.to_string(),
            None => format!("app {id}"),
        })))
    }

    fn app_slug(&self, id: u64) -> Option<&str> {
        self.apps
            .iter()
            .find_map(|(slug, app)| (*app == id).then_some(slug.as_str()))
    }

    /// How the report names a live bypass actor: by its `config.toml` name
    /// where it has one, otherwise by its kind and GitHub name or ID.
    fn actor_name(&self, actor: &ActorRef) -> String {
        if let Some(name) = self
            .actors
            .iter()
            .find_map(|(name, resolved)| (resolved == actor).then_some(name))
        {
            return name.clone();
        }
        match (actor.actor_type.as_str(), actor.id) {
            ("RepositoryRole", Some(id)) => {
                match REPOSITORY_ROLES.iter().find(|(_, role)| *role == id) {
                    Some((role, _)) => format!("role {role}"),
                    None => format!("role {id}"),
                }
            }
            ("Integration", Some(id)) => format!(
                "app {}",
                self.app_slug(id).map_or(id.to_string(), str::to_string)
            ),
            ("Team", Some(id)) => format!("team {id}"),
            ("User", Some(id)) => format!("user {id}"),
            ("DeployKey", _) => "deploy keys".into(),
            ("OrganizationAdmin", _) => "organization admins".into(),
            (other, Some(id)) => format!("{other} {id}"),
            (other, None) => other.to_string(),
        }
    }
}

fn settings(declared: &Map<String, Value>, repository: &Value, report: &mut Report) {
    for (key, want) in declared {
        match repository.get(key) {
            None => report.unverified(format!("setting {key}"), CONTENTS_WRITE),
            Some(have) if have != want => {
                report
                    .drift(DriftKind::Setting, key, want.clone(), have.clone())
                    .critical = release_contract()
                    .iter()
                    .any(|(contract, _)| contract == key);
            }
            Some(_) => {}
        }
    }
}

/// Compare the declared rulesets with the live ones, and return the live ones.
fn rulesets(
    file: &RepositoryFile,
    api: &Api,
    resolved: &Resolved,
    report: &mut Report,
) -> Result<BTreeMap<String, LiveRuleset>> {
    let Read::Found(list) = api.repo("/rulesets?per_page=100")? else {
        report.unverified("ruleset list", ADMINISTRATION_READ);
        return Ok(BTreeMap::new());
    };
    // Organisation rulesets also apply to the repository, but config.toml doesn't manage them.
    let mut undeclared: BTreeMap<&str, u64> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|ruleset| ruleset["source_type"] == "Repository")
        .filter_map(|ruleset| Some((ruleset["name"].as_str()?, ruleset["id"].as_u64()?)))
        .collect();
    let actor_name = |actor: &ActorRef| resolved.actor_name(actor);
    let mut live = BTreeMap::new();
    // Read once, the first time a ruleset's bypass list turns out to be hidden.
    let mut hidden_lists: Option<(BTreeMap<String, u64>, bool)> = None;
    let mut read = |name: &str, id: u64, report: &mut Report| -> Result<Option<Ruleset>> {
        let mut actual = resolved.live(api, name, id, report)?;
        if let Some(hidden) = actual
            .as_mut()
            .and_then(|actual| actual.hidden_bypass.as_mut())
        {
            let (counts, caller_is_release_app) = match &hidden_lists {
                Some(read) => read,
                None => {
                    let caller_is_release_app = api
                        .viewer()?
                        .is_some_and(|viewer| is_release_app(file, &viewer));
                    hidden_lists.insert((api.bypass_counts()?, caller_is_release_app))
                }
            };
            hidden.count = counts.get(name).copied();
            hidden.caller_is_release_app = *caller_is_release_app;
        }
        let targets = actual.as_ref().map(|actual| {
            let target = actual.fields["target"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let include =
                serde_json::from_value(actual.fields["include"].clone()).unwrap_or_default();
            (target, include)
        });
        live.insert(name.to_string(), LiveRuleset { id, targets });
        Ok(actual)
    };

    for decl in &file.rulesets {
        let Some(id) = undeclared.remove(decl.name.as_str()) else {
            ruleset::missing(decl, report);
            continue;
        };
        if let Some(actual) = read(&decl.name, id, report)? {
            let expected = resolved.declared(file, decl);
            ruleset::diff(&decl.name, Some(&expected), &actual, actor_name, report);
        }
    }
    for (name, id) in undeclared {
        if let Some(actual) = read(name, id, report)? {
            ruleset::diff(name, None, &actual, actor_name, report);
        }
    }
    Ok(live)
}

/// Whether `viewer`, the login GraphQL gives the token's owner, is
/// `actors.release-app.login`. A trailing `[bot]` is removed from both first,
/// because GitHub may report an app's bot account with or without it, so
/// `apollo-marvin` and `apollo-marvin[bot]` both match `"apollo-marvin[bot]"`.
fn is_release_app(file: &RepositoryFile, viewer: &str) -> bool {
    let bare = |login: &str| login.strip_suffix("[bot]").unwrap_or(login).to_owned();
    file.actors
        .get(RELEASE_APP)
        .and_then(|actor| actor.login.as_deref())
        .is_some_and(|login| bare(login) == bare(viewer))
}

/// Whether `branch` matches `pattern`, with `~DEFAULT_BRANCH` read as `default_branch`.
fn branch_matches(pattern: &str, branch: &str, default_branch: &str) -> bool {
    match pattern {
        "~DEFAULT_BRANCH" => branch == default_branch,
        pattern => matches(pattern, branch),
    }
}

fn excluded(decl: &RulesetDecl, branch: &str, default_branch: &str) -> bool {
    decl.exclude
        .iter()
        .any(|pattern| branch_matches(pattern, branch, default_branch))
}

/// Whether `decl` applies to `branch`.
fn covers(decl: &RulesetDecl, branch: &str, default_branch: &str) -> bool {
    decl.branches
        .iter()
        .flatten()
        .any(|pattern| branch_matches(pattern, branch, default_branch))
        && !excluded(decl, branch, default_branch)
}

fn classic_protection(
    file: &RepositoryFile,
    api: &Api,
    default_branch: &str,
    report: &mut Report,
) -> Result<()> {
    let Read::Found(branches) = api.repo("/branches?protected=true&per_page=100")? else {
        report.unverified("classic branch protection", ADMINISTRATION_READ);
        return Ok(());
    };
    let covered = branches
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|branch| branch["name"].as_str())
        .filter(|branch| {
            file.rulesets
                .iter()
                .any(|decl| covers(decl, branch, default_branch))
        });
    for branch in covered {
        let path = format!("/branches/{}/protection", urlencoding::encode(branch));
        match api.repo(&path)? {
            Read::Found(_) => {
                report.drift(
                    DriftKind::ClassicProtection,
                    branch,
                    "none: rulesets only",
                    "classic branch protection",
                );
            }
            Read::NotFound => {}
            Read::Forbidden => report.unverified(
                format!("classic protection on {branch}"),
                ADMINISTRATION_READ,
            ),
        }
    }
    Ok(())
}

/// Compare each variable `[policy.variables]` declares. One that isn't set
/// differs with a null value. Undeclared variables aren't read.
fn variables(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<()> {
    for (name, want) in file.variables() {
        let have = match api.repo(&format!("/actions/variables/{name}"))? {
            Read::Found(variable) => variable["value"].clone(),
            Read::NotFound => Value::Null,
            Read::Forbidden => {
                report.unverified(format!("variable {name}"), VARIABLES_READ);
                continue;
            }
        };
        if have != want {
            report.drift(DriftKind::Variable, name, want, have);
        }
    }
    Ok(())
}

/// Each required check must have reported, from its app, on the head of one of
/// the recent PRs into each branch pattern that requires it, as a check run or a
/// commit status. PR heads rather than trunk commits, because checks such as
/// `Validate PR` run only on pull requests. A pattern with no PRs among the most
/// recent 100 has nothing to verify.
fn required_checks_run(
    file: &RepositoryFile,
    api: &Api,
    resolved: &Resolved,
    default_branch: &str,
    report: &mut Report,
) -> Result<()> {
    let Read::Found(pulls) = api.repo("/pulls?state=all&per_page=100")? else {
        report.unverified("recent pull requests", PULL_REQUESTS_READ);
        return Ok(());
    };
    let pulls: Vec<(&str, &str)> = pulls
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pr| Some((pr["base"]["ref"].as_str()?, pr["head"]["sha"].as_str()?)))
        .collect();
    let mut runs: HashMap<&str, BTreeSet<(String, Option<u64>)>> = HashMap::new();
    let mut statuses: HashMap<&str, BTreeSet<(String, Option<String>)>> = HashMap::new();

    for decl in &file.rulesets {
        let checks = resolved.checks(file, decl);
        if checks.is_empty() {
            continue;
        }
        for pattern in decl.branches.iter().flatten() {
            let heads: Vec<&str> = pulls
                .iter()
                .filter(|(base, _)| {
                    branch_matches(pattern, base, default_branch)
                        && !excluded(decl, base, default_branch)
                })
                .map(|(_, head)| *head)
                .take(RECENT_PRS)
                .collect();
            if heads.is_empty() {
                continue;
            }

            // Check runs first, on every head, so statuses are read only for
            // checks no head reported as a check run.
            let mut missing: Vec<&RequiredCheck> = checks.iter().collect();
            for &head in &heads {
                if missing.is_empty() {
                    break;
                }
                if !runs.contains_key(head) {
                    let Read::Found(body) =
                        api.repo(&format!("/commits/{head}/check-runs?per_page=100"))?
                    else {
                        report.unverified("check runs on recent PRs", CHECKS_READ);
                        return Ok(());
                    };
                    runs.insert(head, check_runs(&body));
                }
                missing.retain(|check| {
                    !runs[head].iter().any(|(run, run_app)| {
                        *run == check.name && (check.app.is_none() || *run_app == check.app)
                    })
                });
            }
            for &head in &heads {
                if missing.is_empty() {
                    break;
                }
                if !statuses.contains_key(head) {
                    let Read::Found(body) =
                        api.repo(&format!("/commits/{head}/statuses?per_page=100"))?
                    else {
                        report.unverified("commit statuses on recent PRs", STATUSES_READ);
                        return Ok(());
                    };
                    statuses.insert(head, commit_statuses(&body));
                }
                missing.retain(|check| {
                    !statuses[head].iter().any(|(context, creator)| {
                        *context == check.name && posted_by(check, creator.as_deref())
                    })
                });
            }
            let branches = match pattern.as_str() {
                "~DEFAULT_BRANCH" => default_branch,
                pattern => pattern,
            };
            for check in missing {
                report.drift(
                    DriftKind::RequiredCheck,
                    format!("{} on PRs into {branches}", check.label),
                    format!("reported on one of the last {RECENT_PRS} PR heads"),
                    "not reported",
                );
            }
        }
    }
    Ok(())
}

fn check_runs(body: &Value) -> BTreeSet<(String, Option<u64>)> {
    body["check_runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|run| Some((run["name"].as_str()?.to_string(), run["app"]["id"].as_u64())))
        .collect()
}

/// Each status's context and creator login.
fn commit_statuses(body: &Value) -> BTreeSet<(String, Option<String>)> {
    body.as_array()
        .into_iter()
        .flatten()
        .filter_map(|status| {
            Some((
                status["context"].as_str()?.to_string(),
                status["creator"]["login"].as_str().map(str::to_string),
            ))
        })
        .collect()
}

/// Whether a status with this creator can satisfy `check`. A status carries no
/// app ID, but one an app posts names the app's bot account as its creator, for
/// example `codecov[bot]` for the `codecov` app. A status with no creator counts
/// whoever posted it, since there is nothing to match.
fn posted_by(check: &RequiredCheck, creator: Option<&str>) -> bool {
    match (check.slug.as_deref(), creator) {
        (Some(slug), Some(creator)) => creator.strip_suffix("[bot]") == Some(slug),
        _ => true,
    }
}
