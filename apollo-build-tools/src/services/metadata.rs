//! Workspace metadata operations trait

use miette::Result;
use std::collections::HashSet;
use std::path::PathBuf;

/// Simplified crate metadata for workspace operations
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CrateMeta {
    pub name: String,
    pub version: String,
    /// Path relative to workspace root
    pub path: PathBuf,
    pub is_proc_macro: bool,
    pub is_binary: bool,
    /// Internal dependencies (workspace members only)
    pub internal_deps: Vec<InternalDep>,
}

/// Internal dependency info
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct InternalDep {
    pub name: String,
    /// Whether this is a dev-dependency
    pub is_dev: bool,
    /// Source info (None for path deps, Some("git+url?tag=...") for pinned)
    pub source: Option<String>,
}

/// Workspace metadata operations abstraction
///
/// This trait abstracts cargo_metadata calls, enabling testing without
/// actual cargo operations.
#[allow(dead_code)]
pub trait MetadataOps {
    /// Get workspace root path
    fn workspace_root(&self) -> Result<PathBuf>;

    /// Get list of (crate_name, relative_path) for all workspace members
    fn crate_paths(&self) -> Result<Vec<(String, PathBuf)>>;

    /// Get list of proc macro crate names
    fn proc_macro_crates(&self) -> Result<HashSet<String>>;

    /// Get full metadata for all workspace crates
    fn all_crates(&self) -> Result<Vec<CrateMeta>>;

    /// Get repository URL from workspace metadata
    fn repository_url(&self) -> Result<Option<String>>;
}
