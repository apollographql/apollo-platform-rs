//! Comparing `repository.toml` with the live repository

use super::api::{
    ADMINISTRATION_READ, ActorRef, Api, REPOSITORY_ROLES, Read, VARIABLES_READ, lookup_needs,
};
use super::file::{BypassActor, RepositoryFile, RulesetDecl};
use super::report::{DriftKind, Report};
use super::ruleset::{self, BYPASS_LIST, Bypass, REQUIRED_CHECKS, Ruleset};
use miette::{Result, bail};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The repository variable the release workflows use to skip the release app's pushes.
const RELEASE_BOT_VARIABLE: &str = "RELEASE_BOT_LOGIN";

/// Compare `file` with the repository `api` reads. Items the token can't read
/// are listed in the report as unverified.
///
/// # Errors
///
/// When GitHub can't be reached or answers with an error other than a missing
/// permission, the repository can't be read, or the file names a role other
/// than admin, maintain or write.
pub(crate) fn check(file: &RepositoryFile, api: &Api) -> Result<Report> {
    let mut report = Report::default();
    let Read::Found(repository) = api.repo("")? else {
        bail!("Can't read the repository: check the token and the repository name");
    };

    settings(file, &repository, &mut report)?;
    rulesets(file, api, &mut report)?;
    release_bot_variable(file, api, &mut report)?;
    Ok(report)
}

/// GitHub IDs for the actors and check apps the file names, and what the token
/// needs to look up the ones it couldn't.
struct Resolved {
    actors: BTreeMap<String, ActorRef>,
    unread_actors: BTreeMap<String, &'static str>,
    apps: BTreeMap<String, u64>,
    unread_apps: BTreeMap<String, &'static str>,
}

impl Resolved {
    /// Look up every actor and check app, listing those the token can't see as unverified.
    fn new(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<Self> {
        let mut resolved = Self {
            actors: BTreeMap::new(),
            unread_actors: BTreeMap::new(),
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
                    let needs = lookup_needs(bypass);
                    report.unverified(format!("actors.{name}: {bypass}"), needs);
                    resolved.unread_actors.insert(name.clone(), needs);
                }
            }
        }
        for (group, check_group) in &file.checks {
            let Some(slug) = &check_group.app else {
                continue;
            };
            let app = BypassActor::App(slug.clone());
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
                report.unverified(format!("checks.{group}: {app}"), needs);
            }
        }
        Ok(resolved)
    }

    /// The ruleset `decl` declares.
    fn declared(&self, file: &RepositoryFile, decl: &RulesetDecl) -> Ruleset {
        let mut unread = BTreeMap::new();
        let mut bypass = Bypass::new();
        for entry in &decl.bypass {
            match self.actors.get(&entry.actor) {
                Some(actor) => {
                    bypass.insert(actor.clone(), entry.mode);
                }
                None => {
                    unread.insert(BYPASS_LIST, self.unread_actors[&entry.actor]);
                }
            }
        }
        let mut checks = BTreeSet::new();
        if let Some(group) = decl.required_checks.as_ref().map(|name| &file.checks[name]) {
            let app = group.app.as_deref();
            if let Some(needs) = app.and_then(|slug| self.unread_apps.get(slug)) {
                unread.insert(REQUIRED_CHECKS, *needs);
            }
            checks = group
                .names
                .iter()
                .map(|name| ruleset::check_label(name, app))
                .collect();
        }
        Ruleset {
            fields: ruleset::declared_fields(decl, &checks),
            bypass,
            unread,
        }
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

    /// How the report names a live bypass actor: by its `repository.toml` name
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

fn settings(file: &RepositoryFile, repository: &Value, report: &mut Report) -> Result<()> {
    let declared = serde_json::to_value(&file.settings).map_err(|e| miette::miette!(e))?;
    for (key, want) in declared.as_object().into_iter().flatten() {
        match repository.get(key) {
            // GitHub leaves some merge settings out unless the token can administer the repository.
            None => report.unverified(format!("setting {key}"), ADMINISTRATION_READ),
            Some(have) if have != want => {
                report
                    .drift(DriftKind::Setting, key, want.clone(), have.clone())
                    .critical = matches!(
                    key.as_str(),
                    "allow_merge_commit" | "allow_rebase_merge" | "squash_merge_commit_title"
                );
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn rulesets(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<()> {
    let Read::Found(list) = api.repo("/rulesets?per_page=100")? else {
        report.unverified("ruleset list", ADMINISTRATION_READ);
        return Ok(());
    };
    let resolved = Resolved::new(file, api, report)?;
    // Organisation rulesets also apply to the repository, but repository.toml doesn't manage them.
    let mut live: BTreeMap<&str, u64> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|ruleset| ruleset["source_type"] == "Repository")
        .filter_map(|ruleset| Some((ruleset["name"].as_str()?, ruleset["id"].as_u64()?)))
        .collect();
    let actor_name = |actor: &ActorRef| resolved.actor_name(actor);

    for decl in &file.rulesets {
        let actual = match live.remove(decl.name.as_str()) {
            Some(id) => match resolved.live(api, &decl.name, id, report)? {
                Some(actual) => Some(actual),
                None => continue,
            },
            None => None,
        };
        let expected = resolved.declared(file, decl);
        ruleset::diff(
            &decl.name,
            Some(&expected),
            actual.as_ref(),
            actor_name,
            report,
        );
    }
    for (name, id) in live {
        if let Some(actual) = resolved.live(api, name, id, report)? {
            ruleset::diff(name, None, Some(&actual), actor_name, report);
        }
    }
    Ok(())
}

fn release_bot_variable(file: &RepositoryFile, api: &Api, report: &mut Report) -> Result<()> {
    let want = file.release_app_login();
    let have = match api.repo(&format!("/actions/variables/{RELEASE_BOT_VARIABLE}"))? {
        Read::Found(variable) => variable["value"].clone(),
        Read::NotFound => Value::Null,
        Read::Forbidden => {
            report.unverified(format!("variable {RELEASE_BOT_VARIABLE}"), VARIABLES_READ);
            return Ok(());
        }
    };
    if have != want {
        report.drift(DriftKind::Variable, RELEASE_BOT_VARIABLE, want, have);
    }
    Ok(())
}
