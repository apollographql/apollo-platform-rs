//! Turning drift into the GitHub writes that remove it

use super::api::{ADMINISTRATION_READ, ADMINISTRATION_WRITE, Api, Read, VARIABLES_WRITE};
use super::check::{Comparison, LiveRuleset};
use super::file::{RepositoryFile, RulesetDecl};
use super::report::{Drift, DriftKind, Report, ShownValue};
use crate::services::WriteMethod;
use miette::{Result, WrapErr, bail, miette};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt;

/// What `policy apply` changes, in order, and the drift it leaves to an admin.
pub(crate) struct Plan {
    writes: Vec<Write>,
    /// Undeclared rulesets left in place because pruning wasn't asked for.
    kept: Vec<String>,
    /// Drift no write fixes: classic branch protection and required checks
    /// that haven't reported.
    manual: Vec<Drift>,
    /// Each declared ruleset to be created, with the undeclared ones that share
    /// one of its patterns, as [`undeclared_on_same_refs`] compares them.
    overlaps: Vec<(String, Vec<String>)>,
}

enum Write {
    Settings {
        /// The settings that differ, with their declared values.
        changes: Vec<Drift>,
        /// Settings that don't differ but GitHub requires alongside one that
        /// does, with their live values.
        companions: Map<String, Value>,
    },
    /// Create or update a repository Actions variable. `actual` is null when
    /// the variable isn't set.
    Variable(Drift),
    UpdateRuleset {
        name: String,
        id: u64,
        body: Value,
        /// The fields that differ.
        fields: Vec<String>,
    },
    CreateRuleset {
        name: String,
        body: Value,
    },
    DeleteRuleset {
        name: String,
        id: u64,
    },
}

/// GitHub refuses a squash commit message sent without its title, and the reverse.
const SQUASH_COMMIT: [&str; 2] = ["squash_merge_commit_title", "squash_merge_commit_message"];

impl Plan {
    /// The writes that make the repository match `file`, from what `compare`
    /// found: settings, then rulesets, then variables. Declared rulesets are
    /// updated and created before any undeclared one is deleted, and undeclared
    /// ones are deleted only when `prune` is set. Variables come last so that a
    /// token without Variables: write still gets every rule change made.
    ///
    /// # Errors
    ///
    /// When any item couldn't be read, since a write could then undo something
    /// the comparison didn't see, or when GitHub can't be read for a setting
    /// that must be sent alongside a change.
    pub(crate) fn new(
        file: &RepositoryFile,
        comparison: Comparison,
        prune: bool,
        api: &Api,
    ) -> Result<Self> {
        let Comparison {
            report,
            live,
            requests,
            default_branch,
        } = comparison;
        if !report.unverified.is_empty() {
            let unread = Report {
                items: Vec::new(),
                unverified: report.unverified,
            };
            bail!(
                "Some items couldn't be read, so nothing will be changed. Grant the permissions listed and run it again.\n{unread}"
            );
        }

        let mut changes = Vec::new();
        let mut variables = Vec::new();
        let mut rulesets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut manual = Vec::new();
        for drift in report.items {
            match drift.kind {
                DriftKind::Setting => changes.push(drift),
                DriftKind::Variable => variables.push(Write::Variable(drift)),
                DriftKind::Ruleset => rulesets.entry(drift.name).or_default().extend(drift.field),
                DriftKind::ClassicProtection | DriftKind::RequiredCheck => manual.push(drift),
            }
        }

        let mut writes = Vec::new();
        if !changes.is_empty() {
            let companions = companions(&changes, api)?;
            writes.push(Write::Settings {
                changes,
                companions,
            });
        }
        let mut creates = Vec::new();
        let mut overlaps = Vec::new();
        for decl in &file.rulesets {
            let Some(fields) = rulesets.remove(&decl.name) else {
                continue;
            };
            let body = requests
                .get(&decl.name)
                .cloned()
                .ok_or_else(|| miette!("ruleset \"{}\" couldn't be resolved", decl.name))?;
            let name = decl.name.clone();
            match live.get(&decl.name) {
                Some(live) => {
                    // Drift on a ruleset both sides have always names its field.
                    debug_assert!(!fields.is_empty());
                    writes.push(Write::UpdateRuleset {
                        name,
                        id: live.id,
                        body,
                        fields,
                    });
                }
                None => {
                    let others: Vec<String> =
                        undeclared_on_same_refs(file, decl, &live, &default_branch)
                            .map(str::to_string)
                            .collect();
                    if !others.is_empty() {
                        overlaps.push((name.clone(), others));
                    }
                    creates.push(Write::CreateRuleset { name, body });
                }
            }
        }
        writes.extend(creates);

        let mut kept = Vec::new();
        for name in rulesets.into_keys() {
            match live.get(&name) {
                Some(live) if prune => writes.push(Write::DeleteRuleset { name, id: live.id }),
                _ => kept.push(name),
            }
        }
        writes.extend(variables);

        Ok(Self {
            writes,
            kept,
            manual,
            overlaps,
        })
    }

    /// Whether applying would change nothing.
    pub(crate) fn is_empty(&self) -> bool {
        self.writes.is_empty()
    }

    /// Make each write in order, stopping at the first that fails.
    ///
    /// # Errors
    ///
    /// When GitHub refuses a write. The writes before it have been made.
    pub(crate) fn apply(&self, api: &Api) -> Result<()> {
        for write in &self.writes {
            write
                .send(api)
                .wrap_err_with(|| format!("Couldn't {write}"))?;
        }
        Ok(())
    }
}

/// The live values of the settings GitHub requires alongside `changes` that
/// aren't among them.
///
/// A setting the file declares and that doesn't differ already has its declared
/// value live, so the live value is right whether or not the file manages it.
fn companions(changes: &[Drift], api: &Api) -> Result<Map<String, Value>> {
    let changed = |key: &str| changes.iter().any(|drift| drift.name == key);
    let [title, message] = SQUASH_COMMIT;
    let companion = match (changed(title), changed(message)) {
        (true, false) => message,
        (false, true) => title,
        _ => return Ok(Map::new()),
    };
    let Read::Found(repository) = api.repo("")? else {
        bail!("Can't read the repository: check the token and the repository name");
    };
    let value = repository.get(companion).ok_or_else(|| {
        miette!(
            help = format!("Reading it needs {ADMINISTRATION_READ}."),
            "Can't read {companion}, which GitHub requires alongside {}",
            if companion == title { message } else { title }
        )
    })?;
    Ok(Map::from_iter([(companion.to_string(), value.clone())]))
}

/// The names of live rulesets `file` doesn't declare that include one of
/// `decl`'s patterns.
///
/// Patterns are compared after removing `refs/heads/` or `refs/tags/` and
/// reading `~DEFAULT_BRANCH` as `default_branch`. Patterns that overlap only as
/// globs, such as `release/*` and `release/**`, don't count.
fn undeclared_on_same_refs<'a>(
    file: &'a RepositoryFile,
    decl: &'a RulesetDecl,
    live: &'a BTreeMap<String, LiveRuleset>,
    default_branch: &'a str,
) -> impl Iterator<Item = &'a str> {
    let normalise = move |pattern: &'a str| {
        let pattern = ["refs/heads/", "refs/tags/"]
            .into_iter()
            .find_map(|prefix| pattern.strip_prefix(prefix))
            .unwrap_or(pattern);
        if pattern == "~DEFAULT_BRANCH" {
            default_branch
        } else {
            pattern
        }
    };
    live.iter()
        .filter(|(name, _)| !file.rulesets.iter().any(|decl| &decl.name == *name))
        .filter(move |(_, ruleset)| {
            ruleset.targets.as_ref().is_some_and(|(target, include)| {
                target == decl.target()
                    && decl.patterns().iter().any(|declared| {
                        include
                            .iter()
                            .any(|live| normalise(live) == normalise(declared))
                    })
            })
        })
        .map(|(name, _)| name.as_str())
}

impl Write {
    fn send(&self, api: &Api) -> Result<()> {
        let (method, path, body) = match self {
            Self::Settings {
                changes,
                companions,
            } => {
                let mut body = companions.clone();
                body.extend(
                    changes
                        .iter()
                        .map(|drift| (drift.name.clone(), drift.expected.clone())),
                );
                (WriteMethod::Patch, String::new(), Some(body.into()))
            }
            Self::Variable(drift) => {
                let body = json!({ "name": drift.name, "value": drift.expected });
                if drift.actual.is_null() {
                    (WriteMethod::Post, "/actions/variables".into(), Some(body))
                } else {
                    let path = format!("/actions/variables/{}", drift.name);
                    (WriteMethod::Patch, path, Some(body))
                }
            }
            Self::UpdateRuleset { id, body, .. } => (
                WriteMethod::Put,
                format!("/rulesets/{id}"),
                Some(body.clone()),
            ),
            Self::CreateRuleset { body, .. } => {
                (WriteMethod::Post, "/rulesets".into(), Some(body.clone()))
            }
            Self::DeleteRuleset { id, .. } => {
                (WriteMethod::Delete, format!("/rulesets/{id}"), None)
            }
        };
        let permission = match self {
            Self::Variable(_) => VARIABLES_WRITE,
            _ => ADMINISTRATION_WRITE,
        };
        api.write(method, &path, body.as_ref(), permission)
    }
}

impl fmt::Display for Write {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings {
                changes,
                companions,
            } => {
                f.write_str("update settings: ")?;
                for (i, drift) in changes.iter().enumerate() {
                    let separator = if i == 0 { "" } else { ", " };
                    write!(
                        f,
                        "{separator}{} from {} to {}",
                        drift.name,
                        ShownValue(&drift.actual),
                        ShownValue(&drift.expected)
                    )?;
                }
                for (name, value) in companions {
                    write!(
                        f,
                        ", resending {name} as {} because GitHub requires it",
                        ShownValue(value)
                    )?;
                }
                Ok(())
            }
            Self::Variable(drift) if drift.actual.is_null() => write!(
                f,
                "create variable {} as {}",
                drift.name,
                ShownValue(&drift.expected)
            ),
            Self::Variable(drift) => write!(
                f,
                "update variable {} from {} to {}",
                drift.name,
                ShownValue(&drift.actual),
                ShownValue(&drift.expected)
            ),
            Self::UpdateRuleset { name, fields, .. } => {
                write!(f, "update ruleset \"{name}\": {}", fields.join(", "))
            }
            Self::CreateRuleset { name, .. } => write!(f, "create ruleset \"{name}\""),
            Self::DeleteRuleset { name, .. } => write!(f, "delete ruleset \"{name}\""),
        }
    }
}

impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.writes.is_empty() {
            writeln!(f, "Nothing to change.")?;
        } else {
            writeln!(f, "Changes:")?;
            for write in &self.writes {
                writeln!(f, "  {write}")?;
            }
        }
        if !self.kept.is_empty() {
            writeln!(
                f,
                "Rulesets .build-tools/config.toml doesn't declare, kept (pass --prune to delete them):"
            )?;
            for name in &self.kept {
                writeln!(f, "  \"{name}\"")?;
            }
        }
        if !self.manual.is_empty() {
            writeln!(
                f,
                "To fix by hand, because policy apply doesn't change them:"
            )?;
            let manual = Report {
                items: self.manual.clone(),
                unverified: Vec::new(),
            };
            for line in manual.to_string().lines() {
                writeln!(f, "  {line}")?;
            }
        }
        for (declared, others) in &self.overlaps {
            let others = others
                .iter()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(
                f,
                "warning: ruleset \"{declared}\" will be created on refs that {others} also target. Each applies until it's deleted, which policy apply --prune does for undeclared rulesets, so until then a PR must pass the required checks of all of them, or an admin must bypass a ruleset to merge."
            )?;
        }
        Ok(())
    }
}
