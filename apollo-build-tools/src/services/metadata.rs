//! Workspace metadata operations trait

use miette::Result;
use std::collections::HashSet;
use std::path::PathBuf;

/// Simplified crate metadata for workspace operations
#[derive(Debug, Clone)]
pub(crate) struct CrateMeta {
    pub name: String,
    pub version: String,
    /// Path relative to workspace root
    pub path: PathBuf,
    pub is_proc_macro: bool,
    pub is_binary: bool,
    /// Whether this crate can be published to a registry (`publish` is not an empty list)
    pub is_publishable: bool,
    /// Internal dependencies (workspace members only)
    pub internal_deps: Vec<InternalDep>,
    /// Dependency tables in which this crate lists itself, such as `dev-dependencies` or
    /// `target.'cfg(unix)'.dev-dependencies`
    pub self_dependency_tables: Vec<String>,
}

/// Internal dependency info
#[derive(Debug, Clone)]
pub(crate) struct InternalDep {
    pub name: String,
    /// Source info (None for path deps, Some("git+url?tag=...") for pinned)
    pub source: Option<String>,
}

/// Workspace metadata operations abstraction
///
/// This trait abstracts cargo_metadata calls, enabling testing without
/// actual cargo operations.
pub(crate) trait MetadataOps {
    /// Get list of (crate_name, relative_path) for all workspace members
    fn crate_paths(&self) -> Result<Vec<(String, PathBuf)>>;

    /// Get list of proc macro crate names
    fn proc_macro_crates(&self) -> Result<HashSet<String>>;

    /// Get full metadata for all workspace crates
    fn all_crates(&self) -> Result<Vec<CrateMeta>>;

    /// Get repository URL from workspace metadata
    fn repository_url(&self) -> Result<Option<String>>;
}
