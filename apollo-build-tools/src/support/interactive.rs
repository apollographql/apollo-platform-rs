//! Whether a command may ask questions, and the questions several commands share
//!
//! Every command decides with [`Interactivity::detect`]. A question it can't ask
//! fails with [`MissingAnswers`], which names the flags that answer it, so a run
//! without a terminal never picks an answer the user didn't give.

use crate::services::{Context, FileOps};
use crate::workspace::{CrateInfo, Workspace};
use clap::Args;
use miette::{Diagnostic, IntoDiagnostic, Result, bail};
use std::io::IsTerminal;
use std::path::Path;
use thiserror::Error;

/// `--yes`, for commands that ask questions with a default answer or ask for confirmation.
#[derive(Args, Debug, Default, Clone)]
pub(crate) struct YesArg {
    /// Accept each question's default answer and skip the confirmation
    #[arg(long)]
    pub yes: bool,
}

/// How a run answers the questions a command would ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Interactivity {
    /// Standard input and standard error are terminals: ask.
    Prompt,
    /// `--yes`: take each question's default answer and skip confirmations.
    AcceptDefaults,
    /// No terminal, or a CI run: every answer must come from a flag.
    FlagsOnly,
}

impl Interactivity {
    /// Decide from `--yes`, CI mode (`CI` or `--ci`) and whether standard input
    /// and standard error are terminals. Test builds never prompt.
    pub(crate) fn detect(ctx: &Context, yes: bool) -> Self {
        let terminal =
            !cfg!(test) && std::io::stdin().is_terminal() && std::io::stderr().is_terminal();
        Self::decide(yes, ctx.ci.enabled, terminal)
    }

    fn decide(yes: bool, ci: bool, terminal: bool) -> Self {
        if yes {
            Self::AcceptDefaults
        } else if ci || !terminal {
            Self::FlagsOnly
        } else {
            Self::Prompt
        }
    }

    pub(crate) fn can_prompt(self) -> bool {
        self == Self::Prompt
    }

    /// Ask the user to confirm `question`, with `default` preselected.
    ///
    /// `--yes` confirms. A run that can't ask fails, naming `--yes`.
    pub(crate) fn confirm(self, question: &str, default: bool) -> Result<bool> {
        match self {
            Self::Prompt => cliclack::confirm(question)
                .initial_value(default)
                .interact()
                .into_diagnostic(),
            Self::AcceptDefaults => Ok(true),
            Self::FlagsOnly => Err(MissingAnswers::required("--yes").into()),
        }
    }
}

/// A run that couldn't prompt lacked the answers its questions need.
#[derive(Debug, Error, Diagnostic, PartialEq)]
#[error("Can't ask here, so pass {}", .flags.join(", "))]
#[diagnostic(code(missing_answers), help("{}", self.help()))]
pub(crate) struct MissingAnswers {
    /// Each unanswered question, as the flag (or flags) that would answer it.
    pub flags: Vec<String>,
    /// Whether every one of those questions has a default `--yes` would accept.
    pub defaults: bool,
}

impl MissingAnswers {
    /// A question with no default, such as which crate to release.
    pub(crate) fn required(flag: impl Into<String>) -> Self {
        Self {
            flags: vec![flag.into()],
            defaults: false,
        }
    }

    /// Fail naming `flags`, questions with no default, unless it is empty.
    pub(crate) fn check(flags: &[&str]) -> Result<()> {
        if flags.is_empty() {
            return Ok(());
        }
        Err(Self {
            flags: flags.iter().map(|flag| flag.to_string()).collect(),
            defaults: false,
        }
        .into())
    }

    fn help(&self) -> &'static str {
        if self.defaults {
            "Or pass --yes to accept the answer each question suggests."
        } else {
            "Commands ask only in a terminal, when neither `CI` nor --ci is set and --yes isn't passed."
        }
    }
}

/// Ask which crate to use, or fail naming `<CRATE>` when the run can't prompt.
///
/// Excludes proc macro crates since they are implementation details.
pub(crate) fn select_crate(
    interactivity: Interactivity,
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<String> {
    select_from_workspace(interactivity, workspace_root, fs, name_with_version)
}

/// Ask which crate to use and return its directory relative to the workspace
/// root (e.g. "apollo-errors/crates/apollo-errors"), or fail naming `<CRATE>`
/// when the run can't prompt.
///
/// Excludes proc macro crates since they are implementation details.
pub(crate) fn select_crate_path(
    interactivity: Interactivity,
    workspace_root: &Path,
    fs: &dyn FileOps,
) -> Result<String> {
    select_from_workspace(interactivity, workspace_root, fs, path_with_name)
}

/// A picker row: the value returned when it's chosen, and the hint shown
/// beside it while it's highlighted.
type Row = (String, String);

fn name_with_version(crate_info: &CrateInfo) -> Row {
    (crate_info.name.clone(), format!("v{}", crate_info.version))
}

fn path_with_name(crate_info: &CrateInfo) -> Row {
    (
        crate_info.path.to_string_lossy().into_owned(),
        crate_info.name.clone(),
    )
}

/// Show a filterable list of the workspace's crates and return the value of
/// the chosen row.
fn select_from_workspace(
    interactivity: Interactivity,
    workspace_root: &Path,
    fs: &dyn FileOps,
    row: fn(&CrateInfo) -> Row,
) -> Result<String> {
    if !interactivity.can_prompt() {
        return Err(MissingAnswers::required("<CRATE>").into());
    }

    let workspace = Workspace::load(workspace_root, fs)?;
    let mut selector = cliclack::select("Select a crate").filter_mode();
    for (value, hint) in rows(&workspace, row)? {
        selector = selector.item(value.clone(), value, hint);
    }
    selector
        .interact()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))
}

/// The picker's rows, sorted by crate name.
///
/// Errors when the workspace has no crates, or only proc macro crates.
fn rows(workspace: &Workspace, row: fn(&CrateInfo) -> Row) -> Result<Vec<Row>> {
    if workspace.crates.is_empty() {
        bail!("No crates found in workspace");
    }

    // Filter out proc macro crates - they are implementation details
    let mut crates: Vec<_> = workspace
        .crates
        .values()
        .filter(|c| !c.is_proc_macro)
        .collect();
    crates.sort_by(|a, b| a.name.cmp(&b.name));

    if crates.is_empty() {
        bail!("No selectable crates found (all crates are proc macros)");
    }

    Ok(crates.into_iter().map(row).collect())
}

/// Information about a related crate that could be included in a release
#[derive(Debug)]
pub(crate) struct RelatedCrate {
    /// Name of the related crate
    pub name: String,
    /// Unreleased commit messages (first line only)
    pub commits: Vec<String>,
}

/// Find related crates that have unreleased changes
///
/// Finds crates in two ways:
/// 1. All internal dependencies (direct and transitive) of the primary crate
/// 2. Any crate whose name starts with `{primary}-` (catches dev-dependencies and related crates)
///
/// Returns any that have unreleased changes or have never been released.
pub(crate) fn find_related_crates_with_changes(
    workspace: &Workspace,
    primary_crate: &str,
) -> Vec<RelatedCrate> {
    use std::collections::HashSet;

    let mut found = HashSet::new();
    let mut to_visit = vec![primary_crate.to_string()];
    let prefix = format!("{primary_crate}-");

    // Traverse all dependencies (direct and transitive)
    while let Some(crate_name) = to_visit.pop() {
        if found.contains(&crate_name) {
            continue;
        }
        found.insert(crate_name.clone());

        if let Some(crate_info) = workspace.get_crate(&crate_name) {
            // Add all internal dependencies to the visit queue
            for dep_name in crate_info.internal_deps.keys() {
                if !found.contains(dep_name) {
                    to_visit.push(dep_name.clone());
                }
            }
        }
    }

    // Also find crates by name prefix (catches dev-dependencies and related crates)
    for name in workspace.crates.keys() {
        if name.starts_with(&prefix) {
            found.insert(name.clone());
        }
    }

    // Build the result list with only crates that have changes
    let mut related = Vec::new();
    for crate_name in found {
        // Skip the primary crate itself
        if crate_name == primary_crate {
            continue;
        }

        if let Some(crate_info) = workspace.get_crate(&crate_name)
            && (crate_info.has_changes() || crate_info.last_tag.is_none())
        {
            let commits: Vec<String> = crate_info
                .commits_since_tag
                .iter()
                .map(|c| c.message.clone())
                .collect();
            related.push(RelatedCrate {
                name: crate_name,
                commits,
            });
        }
    }

    // Sort by name for consistent ordering
    related.sort_by(|a, b| a.name.cmp(&b.name));

    related
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::fixtures::CrateBuilder;

    fn workspace(crates: Vec<CrateInfo>) -> Workspace {
        Workspace::from_crates(crates)
    }

    fn mixed_workspace() -> Workspace {
        workspace(vec![
            CrateBuilder::new("zebra").version("2.0.0").build(),
            CrateBuilder::new("apollo-macros").proc_macro().build(),
            CrateBuilder::new("apollo-errors").version("1.2.0").build(),
        ])
    }

    fn row(value: &str, hint: &str) -> Row {
        (value.to_string(), hint.to_string())
    }

    #[test]
    fn crate_rows_are_sorted_names_with_versions_and_skip_proc_macros() {
        let rows = rows(&mixed_workspace(), name_with_version).unwrap();

        assert_eq!(
            rows,
            vec![row("apollo-errors", "v1.2.0"), row("zebra", "v2.0.0")]
        );
    }

    #[test]
    fn path_rows_are_paths_with_crate_names() {
        let rows = rows(&mixed_workspace(), path_with_name).unwrap();

        assert_eq!(
            rows,
            vec![
                row("crates/apollo-errors", "apollo-errors"),
                row("crates/zebra", "zebra")
            ]
        );
    }

    #[test]
    fn rows_error_for_an_empty_workspace() {
        let err = rows(&workspace(vec![]), name_with_version).unwrap_err();

        assert_eq!(err.to_string(), "No crates found in workspace");
    }

    #[test]
    fn rows_error_when_every_crate_is_a_proc_macro() {
        let only_macros = workspace(vec![
            CrateBuilder::new("apollo-macros").proc_macro().build(),
        ]);

        let err = rows(&only_macros, name_with_version).unwrap_err();

        assert_eq!(
            err.to_string(),
            "No selectable crates found (all crates are proc macros)"
        );
    }

    #[test]
    fn a_terminal_in_ci_takes_answers_only_from_flags() {
        assert_eq!(
            Interactivity::decide(false, true, true),
            Interactivity::FlagsOnly
        );
        assert_eq!(
            Interactivity::decide(false, false, true),
            Interactivity::Prompt
        );
        assert_eq!(
            Interactivity::decide(true, false, true),
            Interactivity::AcceptDefaults
        );
    }

    #[test]
    fn missing_answers_names_every_reason_a_run_cannot_ask() {
        let error = MissingAnswers::required("<CRATE>");
        assert_eq!(error.to_string(), "Can't ask here, so pass <CRATE>");
        assert_eq!(
            error.help(),
            "Commands ask only in a terminal, when neither `CI` nor --ci is set and --yes isn't passed."
        );
    }
}
