//! Interactive terminal prompts
//!
//! Provides utilities for interactive crate selection when running in a TTY.

use crate::workspace::Workspace;
use dialoguer::FuzzySelect;
use miette::{bail, Result};
use std::io::IsTerminal;
use std::path::Path;

/// Check if stdin is an interactive terminal
pub(crate) fn is_interactive() -> bool {
    std::io::stdin().is_terminal()
}

/// Prompt the user to select a crate from the workspace
///
/// Returns `None` if not running in an interactive terminal.
pub(crate) fn select_crate(workspace_root: &Path) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let workspace = Workspace::load(workspace_root)?;

    if workspace.crates.is_empty() {
        bail!("No crates found in workspace");
    }

    let mut crates: Vec<_> = workspace.crates.values().collect();
    crates.sort_by(|a, b| a.name.cmp(&b.name));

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
/// Returns the relative path to the crate directory (e.g., "apollo-errors/crates/apollo-errors").
/// Returns `None` if not running in an interactive terminal.
pub(crate) fn select_crate_path(workspace_root: &Path) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let workspace = Workspace::load(workspace_root)?;

    if workspace.crates.is_empty() {
        bail!("No crates found in workspace");
    }

    let mut crates: Vec<_> = workspace.crates.values().collect();
    crates.sort_by(|a, b| a.name.cmp(&b.name));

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
