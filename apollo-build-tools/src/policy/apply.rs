//! Turning drift into the GitHub writes that remove it

use super::api::{ADMINISTRATION_READ, Api, Read};
use super::report::{Drift, DriftKind, Report, ShownValue};
use crate::services::WriteMethod;
use miette::{Result, WrapErr, bail, miette};
use serde_json::{Map, Value};
use std::fmt;

/// What `policy apply` changes, in order, and the drift it leaves to an admin.
pub(crate) struct Plan {
    writes: Vec<Write>,
    /// Drift no write fixes, such as classic branch protection, the release
    /// bot variable, and required checks that haven't reported.
    manual: Vec<Drift>,
}

enum Write {
    Settings {
        /// The settings that differ, with their declared values.
        changes: Vec<Drift>,
        /// Settings that don't differ but GitHub requires alongside one that
        /// does, with their live values.
        companions: Map<String, Value>,
    },
}

/// GitHub refuses a squash commit message sent without its title, and the reverse.
const SQUASH_COMMIT: [&str; 2] = ["squash_merge_commit_title", "squash_merge_commit_message"];

impl Plan {
    /// The writes that remove the drift in `report`.
    ///
    /// # Errors
    ///
    /// When any item couldn't be read, since a write could then undo something
    /// the comparison didn't see, or when GitHub can't be read for a setting
    /// that must be sent alongside a change.
    pub(crate) fn new(report: Report, api: &Api) -> Result<Self> {
        if !report.unverified.is_empty() {
            let unread = Report {
                items: Vec::new(),
                unverified: report.unverified,
            };
            bail!(
                "Some items couldn't be read, so nothing will be changed. Grant the permissions listed and run it again.\n{unread}"
            );
        }

        let (changes, manual): (Vec<Drift>, Vec<Drift>) = report
            .items
            .into_iter()
            .partition(|drift| drift.kind == DriftKind::Setting);
        let mut writes = Vec::new();
        if !changes.is_empty() {
            let companions = companions(&changes, api)?;
            writes.push(Write::Settings {
                changes,
                companions,
            });
        }
        Ok(Self { writes, manual })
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

impl Write {
    fn send(&self, api: &Api) -> Result<()> {
        match self {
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
                api.write(WriteMethod::Patch, "", Some(&body.into()))
            }
        }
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
        Ok(())
    }
}
