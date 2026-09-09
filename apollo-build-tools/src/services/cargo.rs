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

    /// Publish a crate to a private registry
    fn publish(&self, crate_name: &str, registry: &str, dry_run: bool) -> Result<()>;

    /// Publish a crate to crates.io
    fn publish_crates_io(&self, crate_name: &str, dry_run: bool) -> Result<()>;

    /// Publish a crate from a specific manifest path to a private registry
    fn publish_at_path(&self, manifest_path: &Path, registry: &str, dry_run: bool) -> Result<()>;

    /// Publish a crate to crates.io from a specific manifest path
    fn publish_crates_io_at_path(&self, manifest_path: &Path, dry_run: bool) -> Result<()>;

    /// Search for a crate in a private registry, returning matching version strings
    fn search(&self, crate_name: &str, registry: &str) -> Result<Vec<String>>;

    /// Search for a crate on crates.io, returning published version strings
    fn search_crates_io(&self, crate_name: &str) -> Result<Vec<String>>;

    /// Add an owner to a published crate on crates.io
    fn add_owner(&self, crate_name: &str, owner: &str) -> Result<()>;
}
