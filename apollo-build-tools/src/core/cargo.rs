//! Cargo operations
//!
//! This module provides cargo operations for the build tools.
//! Functions delegate to the `CargoOps` trait implementation for testability.

use super::services::{CargoOps, RealCargoOps};
use miette::Result;
use std::path::Path;

/// Create a real cargo operations instance for the given workspace
fn cargo_ops(workspace_root: &Path) -> RealCargoOps {
    RealCargoOps::new(workspace_root.to_path_buf())
}

/// Update Cargo.lock file to reflect current Cargo.toml versions
///
/// This runs `cargo update --workspace` to regenerate the lock file
/// after version bumps in Cargo.toml files.
pub(crate) fn update_lockfile(workspace_root: &Path) -> Result<()> {
    cargo_ops(workspace_root).update_lockfile()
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
    cargo_ops(workspace_root).publish(crate_name, registry, dry_run)
}
