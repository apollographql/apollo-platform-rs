//! Git operations trait

use miette::Result;
use std::path::Path;

/// Git operations abstraction
///
/// This trait abstracts git subprocess calls, enabling testing without
/// actual git operations.
pub trait GitOps {
    // Query operations (read-only)

    /// Get diff between base ref and working tree
    fn diff(&self, base_ref: &str) -> Result<String>;

    /// Get diff for a specific path
    fn diff_path(&self, base_ref: &str, path: &Path) -> Result<String>;

    /// Get commit log between base and HEAD
    fn log(&self, base_ref: &str, path: Option<&Path>) -> Result<String>;

    /// Get porcelain status output
    fn status_porcelain(&self) -> Result<String>;

    /// List tags matching pattern
    fn tags(&self, pattern: &str) -> Result<Vec<String>>;

    /// List local branches matching pattern
    fn branches(&self, pattern: &str) -> Result<Vec<String>>;

    /// List remote branches matching pattern
    fn remote_branches(&self, pattern: &str) -> Result<Vec<String>>;

    /// Get current branch name
    fn current_branch(&self) -> Result<String>;

    /// Check if local branch exists
    fn branch_exists(&self, name: &str) -> Result<bool>;

    /// Check if remote branch exists
    fn remote_branch_exists(&self, name: &str) -> Result<bool>;

    /// Check if tag exists
    fn tag_exists(&self, tag: &str) -> Result<bool>;

    /// Get changed files between base ref and HEAD
    fn changed_files(&self, base_ref: &str) -> Result<Vec<String>>;

    /// Get git config value
    fn config_get(&self, key: &str) -> Result<Option<String>>;

    // Mutation operations (write)

    /// Checkout existing branch
    fn checkout(&self, branch: &str) -> Result<()>;

    /// Create and checkout new branch
    fn create_branch(&self, name: &str) -> Result<()>;

    /// Delete local branch
    fn delete_branch(&self, name: &str) -> Result<()>;

    /// Stage a file
    fn add(&self, path: &Path) -> Result<()>;

    /// Stage all changes
    fn add_all(&self) -> Result<()>;

    /// Create commit with message
    fn commit(&self, message: &str) -> Result<()>;

    /// Create empty commit
    fn commit_empty(&self, message: &str) -> Result<()>;

    /// Create local tag
    fn create_tag(&self, tag: &str) -> Result<()>;

    /// Merge branch into current (no-ff)
    fn merge(&self, source: &str, message: &str) -> Result<()>;

    /// Set git config value
    fn config_set(&self, key: &str, value: &str) -> Result<()>;

    // Remote operations

    /// Fetch from origin
    fn fetch(&self) -> Result<()>;

    /// Fetch specific branch from origin
    fn fetch_branch(&self, name: &str) -> Result<()>;

    /// Push current branch to origin
    fn push(&self, dry_run: bool) -> Result<()>;

    /// Force push current branch to origin
    fn force_push(&self, dry_run: bool) -> Result<()>;

    /// Push tag to origin
    fn push_tag(&self, tag: &str, dry_run: bool) -> Result<()>;

    /// Delete remote branch
    fn delete_remote_branch(&self, name: &str, dry_run: bool) -> Result<()>;

    /// Push ref as new remote branch
    fn push_ref_as_branch(&self, git_ref: &str, branch_name: &str, dry_run: bool) -> Result<()>;

    /// Configure git URL redirect (for local dep resolution)
    fn configure_url_redirect(&self, local_url: &str, remote_url: &str) -> Result<()>;
}
