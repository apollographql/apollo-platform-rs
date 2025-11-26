//! Interactive terminal prompts
//!
//! Provides utilities for interactive crate selection when running in a TTY.

use crate::graph::DependencyGraph;
use dialoguer::FuzzySelect;
use miette::{bail, Result};
use std::io::IsTerminal;
use std::path::Path;

/// Check if stdin is an interactive terminal
pub fn is_interactive() -> bool {
    std::io::stdin().is_terminal()
}

/// Prompt the user to select a crate from the workspace
///
/// Returns `None` if not running in an interactive terminal.
pub fn select_crate(workspace_root: &Path) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let graph = DependencyGraph::new(workspace_root)?;
    let crates = graph.list_crates();

    if crates.is_empty() {
        bail!("No crates found in workspace");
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
/// Returns the relative path to the crate directory (e.g., "apollo-errors/crates/apollo-errors").
/// Returns `None` if not running in an interactive terminal.
pub fn select_crate_path(workspace_root: &Path) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    let graph = DependencyGraph::new(workspace_root)?;
    let crates = graph.list_crates();

    if crates.is_empty() {
        bail!("No crates found in workspace");
    }

    // Convert absolute paths to relative paths for display
    let items: Vec<String> = crates
        .iter()
        .map(|c| {
            let rel_path = c
                .path
                .strip_prefix(workspace_root)
                .unwrap_or(&c.path)
                .to_string_lossy();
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
            let rel_path = crates[idx]
                .path
                .strip_prefix(workspace_root)
                .unwrap_or(&crates[idx].path)
                .to_string_lossy()
                .to_string();
            Ok(Some(rel_path))
        }
        None => Ok(None),
    }
}
