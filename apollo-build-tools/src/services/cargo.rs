//! Cargo operations trait

use miette::Result;

/// Cargo operations abstraction
///
/// This trait abstracts cargo subprocess calls, enabling testing without
/// actual cargo operations.
pub trait CargoOps {
    /// Update Cargo.lock file
    fn update_lockfile(&self) -> Result<()>;

    /// Publish a crate to a registry
    fn publish(&self, crate_name: &str, registry: &str, dry_run: bool) -> Result<()>;
}
