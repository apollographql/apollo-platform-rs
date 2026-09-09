//! Interactive terminal prompts
//!
//! Provides utilities for interactive crate selection when running in a TTY.

use crate::services::FileOps;
use crate::workspace::Workspace;
use dialoguer::FuzzySelect;
use miette::{Result, bail};
use std::io::IsTerminal;
use std::path::Path;

/// Check if stdin is an interactive terminal.
///
/// Returns `false` in test builds and when the `CI` environment variable is
/// set, so automated runs never block on terminal prompts.
pub(crate) fn is_interactive() -> bool {
    if cfg!(test) || std::env::var("CI").is_ok() {
        return false;
    }
    std::io::stdin().is_terminal()
}

/// Prompt the user to select a crate from the workspace
///
/// Excludes proc macro crates since they are implementation details.
/// Returns `None` if not running in an interactive terminal.
pub(crate) fn select_crate(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let workspace = Workspace::load(workspace_root, fs)?;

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

    let items: Vec<String> = crates
        .iter()
        .map(|c| format!("{} (v{})", c.name, c.version))
        .collect();

    let selection = FuzzySelect::new()
        .with_prompt("Select a crate")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(crates[idx].name.clone())),
        None => Ok(None),
    }
}

/// Prompt the user to select a crate path from the workspace
///
/// Excludes proc macro crates since they are implementation details.
/// Returns the relative path to the crate directory (e.g., "apollo-errors/crates/apollo-errors").
/// Returns `None` if not running in an interactive terminal.
pub(crate) fn select_crate_path(workspace_root: &Path, fs: &dyn FileOps) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let workspace = Workspace::load(workspace_root, fs)?;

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

    // Convert paths to relative paths for display
    let items: Vec<String> = crates
        .iter()
        .map(|c| {
            let rel_path = c.path.to_string_lossy();
            format!("{} - {}", c.name, rel_path)
        })
        .collect();

    let selection = FuzzySelect::new()
        .with_prompt("Select a crate")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => {
            let rel_path = crates[idx].path.to_string_lossy().to_string();
            Ok(Some(rel_path))
        }
        None => Ok(None),
    }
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
