//! Interactive terminal prompts
//!
//! Provides utilities for interactive crate selection when running in a TTY.

use crate::services::{Context, FileOps};
use crate::workspace::Workspace;
use dialoguer::{Confirm, FuzzySelect, Input};
use miette::{Result, bail};
use semver::Version;
use std::collections::HashSet;
use std::io::IsTerminal;
use std::path::Path;

/// Check if stdin is an interactive terminal
pub(crate) fn is_interactive() -> bool {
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

/// Prompt the user to select a release branch
///
/// Lists all release branches (release/*-v*) from both local and remote,
/// excluding -rc and -final derivative branches.
/// Returns `None` if not running in an interactive terminal.
pub(crate) fn select_release_branch(ctx: &Context) -> Result<Option<String>> {
    if !is_interactive() {
        return Ok(None);
    }

    // Fetch latest remote refs
    let _ = ctx.git.fetch();

    // Collect release branches from both local and remote
    let local_branches = ctx.git.branches("release/*")?;
    let remote_branches = ctx.git.remote_branches("release/*")?;

    // Combine and dedupe, filtering out -rc and -final branches
    let mut branches: HashSet<String> = HashSet::new();
    for branch in local_branches.into_iter().chain(remote_branches) {
        // Only include main release branches (not -rc or -final)
        if !branch.ends_with("-rc") && !branch.ends_with("-final") {
            branches.insert(branch);
        }
    }

    if branches.is_empty() {
        bail!("No release branches found. Create one with: release prepare <CRATE>");
    }

    let mut branches: Vec<_> = branches.into_iter().collect();
    branches.sort();

    let selection = FuzzySelect::new()
        .with_prompt("Select a release branch to abort")
        .items(&branches)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(branches[idx].clone())),
        None => Ok(None),
    }
}

/// Prompt the user for confirmation before proceeding
///
/// Returns `true` if the user confirms, `false` if they decline.
/// Returns `true` automatically if not running in an interactive terminal (for CI/scripts).
pub(crate) fn confirm(prompt: &str) -> Result<bool> {
    if !is_interactive() {
        return Ok(true);
    }

    let confirmed = Confirm::new()
        .with_prompt(prompt)
        .default(false)
        .interact()
        .map_err(|e| miette::miette!("Confirmation cancelled: {}", e))?;

    Ok(confirmed)
}

/// Prompt the user to confirm or change the release version
///
/// Shows the calculated version and allows the user to enter a different one.
/// Returns `None` if not running in an interactive terminal (uses calculated version).
/// Returns `Some(version)` if the user enters a different version.
pub(crate) fn prompt_version(calculated_version: &Version) -> Result<Option<Version>> {
    if !is_interactive() {
        return Ok(None);
    }

    let input: String = Input::new()
        .with_prompt("Version")
        .default(calculated_version.to_string())
        .interact_text()
        .map_err(|e| miette::miette!("Input cancelled: {}", e))?;

    let input = input.trim();

    // If they kept the default, no override needed
    if input == calculated_version.to_string() {
        return Ok(None);
    }

    // Parse the new version
    let version = Version::parse(input)
        .map_err(|e| miette::miette!("Invalid version '{}': {}", input, e))?;

    Ok(Some(version))
}
