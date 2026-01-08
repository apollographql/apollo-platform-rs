//! Cargo operations

use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;
use std::process::Command;

/// Update Cargo.lock file to reflect current Cargo.toml versions
///
/// This runs `cargo update --workspace` to regenerate the lock file
/// after version bumps in Cargo.toml files.
pub(crate) fn update_lockfile(workspace_root: &Path) -> Result<()> {
    let output = Command::new("cargo")
        .args(["update", "--workspace"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to update Cargo.lock: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Publish a crate to a registry
///
/// Runs `cargo publish --registry <registry> -p <crate>` to publish
/// the crate to the specified registry.
pub(crate) fn publish_crate(
    workspace_root: &Path,
    crate_name: &str,
    registry: &str,
    dry_run: bool,
) -> Result<()> {
    let mut args = vec!["publish", "--registry", registry, "-p", crate_name];

    if dry_run {
        args.push("--dry-run");
    }

    let output = Command::new("cargo")
        .args(&args)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to publish crate '{}' to registry '{}': {}",
            crate_name,
            registry,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}
