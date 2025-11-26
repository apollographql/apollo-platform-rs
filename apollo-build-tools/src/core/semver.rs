//! Semver checking using cargo-semver-checks

use crate::core::git;
use miette::{IntoDiagnostic, Result};
use std::path::Path;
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
pub fn check_crate(workspace_root: &Path, crate_name: &str) -> Result<SemverResult> {
    // Get latest tag
    let latest_tag = git::get_latest_tag(workspace_root, crate_name)?;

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

/// Detect changed crates from diff
pub fn detect_changed_crates(workspace_root: &Path, base_ref: &str) -> Result<Vec<String>> {
    let files = git::get_changed_files(workspace_root, base_ref)?;
    let mut crates = std::collections::HashSet::new();

    for file in files {
        let parts: Vec<&str> = file.split('/').collect();
        if !parts.is_empty() {
            let first = parts[0];
            // Check if it looks like a crate directory
            if first.ends_with("-rs") || is_crate_dir(workspace_root, first) {
                crates.insert(first.to_string());
            }
        }
    }

    Ok(crates.into_iter().collect())
}

fn is_crate_dir(workspace_root: &Path, name: &str) -> bool {
    workspace_root.join(name).join("Cargo.toml").exists()
}
