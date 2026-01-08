//! Semver checking using cargo-semver-checks

use crate::core::git;
use crate::core::services::Context;
use cargo_metadata::MetadataCommand;
use miette::{IntoDiagnostic, Result};
use std::process::Command;

/// Result of semver checking
#[derive(Debug)]
pub struct SemverResult {
    /// Whether the crate has been released
    pub is_released: bool,
    /// Latest release tag (if released)
    pub latest_tag: Option<String>,
    /// Whether breaking changes were detected
    pub has_breaking_changes: bool,
    /// Output from cargo-semver-checks
    pub output: Option<String>,
}

/// Check a crate for semver violations
pub fn check_crate(ctx: &Context, crate_name: &str) -> Result<SemverResult> {
    let workspace_root = ctx.workspace_root();
    // Get latest tag
    let latest_tag = git::get_latest_tag(&*ctx.git, crate_name)?;

    let Some(tag) = latest_tag else {
        println!(
            "No release tags found for {} - skipping semver check",
            crate_name
        );
        return Ok(SemverResult {
            is_released: false,
            latest_tag: None,
            has_breaking_changes: false,
            output: None,
        });
    };

    println!("Running cargo-semver-checks against {}...", tag);

    let output = Command::new("cargo")
        .args([
            "semver-checks",
            "--package",
            crate_name,
            "--baseline-rev",
            &tag,
        ])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    let semver_output = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let has_breaking = !output.status.success();

    if has_breaking {
        println!("  ⚠️  Breaking changes detected!");
    } else {
        println!("  ✓ No breaking changes");
    }

    Ok(SemverResult {
        is_released: true,
        latest_tag: Some(tag),
        has_breaking_changes: has_breaking,
        output: Some(semver_output),
    })
}

/// Detect changed crates from diff using cargo_metadata
pub fn detect_changed_crates(ctx: &Context, base_ref: &str) -> Result<Vec<String>> {
    let workspace_root = ctx.workspace_root();
    let changed_files = ctx.git.changed_files(base_ref)?;

    // Load workspace metadata to get crate paths
    let metadata = MetadataCommand::new()
        .manifest_path(workspace_root.join("Cargo.toml"))
        .exec()
        .into_diagnostic()?;

    // Build a map of crate paths to crate names
    let mut crate_paths: Vec<(String, String)> = Vec::new();
    for member_id in &metadata.workspace_members {
        if let Some(package) = metadata.packages.iter().find(|p| &p.id == member_id)
            && let Some(manifest_dir) = package.manifest_path.parent()
        {
            // Get path relative to workspace root
            if let Ok(rel_path) = manifest_dir.strip_prefix(&metadata.workspace_root) {
                crate_paths.push((rel_path.to_string(), package.name.clone()));
            }
        }
    }

    // Sort by path length descending so we match the most specific path first
    crate_paths.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

    let mut changed_crates = std::collections::HashSet::new();

    for file in &changed_files {
        // Find which crate this file belongs to
        for (crate_path, crate_name) in &crate_paths {
            if file.starts_with(crate_path) {
                changed_crates.insert(crate_name.clone());
                break;
            }
        }
    }

    Ok(changed_crates.into_iter().collect())
}
