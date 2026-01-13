//! Cargo operations trait

use miette::Result;
use std::path::Path;

/// Cargo operations abstraction
///
/// This trait abstracts cargo subprocess calls, enabling testing without
/// actual cargo operations.
pub(crate) trait CargoOps {
    /// Update Cargo.lock file
    fn update_lockfile(&self) -> Result<()>;

    /// Publish a crate to a registry
    fn publish(&self, crate_name: &str, registry: &str, dry_run: bool) -> Result<()>;

    /// Publish a crate from a specific manifest path
    fn publish_at_path(&self, manifest_path: &Path, registry: &str, dry_run: bool) -> Result<()>;

    /// Search for a crate in a registry, returning matching version strings
    fn search(&self, crate_name: &str, registry: &str) -> Result<Vec<String>>;
}
