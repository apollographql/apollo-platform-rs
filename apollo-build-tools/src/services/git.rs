//! Git operations trait

use miette::Result;
use std::path::Path;

/// Git operations abstraction
///
/// This trait abstracts git subprocess calls, enabling testing without
/// actual git operations.
pub(crate) trait GitOps {
    // Query operations (read-only)

    /// Get diff between base ref and working tree
    fn diff(&self, base_ref: &str) -> Result<String>;

    // Commit log operations

    /// Get the commit hash that added a file (follows renames)
    fn log_file_commit(&self, path: &Path) -> Result<Option<String>>;

    /// Get full commit message body
    fn log_commit_message(&self, commit: &str) -> Result<String>;

    /// Get commit subject line (first line)
    fn log_commit_subject(&self, commit: &str) -> Result<String>;

    /// Get commit author email
    fn log_commit_author_email(&self, commit: &str) -> Result<String>;

    /// Get commit author name
    fn log_commit_author_name(&self, commit: &str) -> Result<String>;

    /// Get ISO date when file was added (follows renames)
    fn log_file_date(&self, path: &Path) -> Result<Option<String>>;

    /// Get commits in range as (hash, message) pairs
    fn log_commits(&self, base_ref: &str) -> Result<Vec<(String, String)>>;

    /// Get commits in range with file changes as (hash, message, files) tuples
    /// If base_ref returns an error (e.g. invalid ref), falls back to last `limit` commits
    fn log_commits_with_files(
        &self,
        base_ref: &str,
        limit: usize,
    ) -> Result<Vec<(String, String, Vec<String>)>>;

    /// List tags matching pattern, sorted by version (most recent first)
    fn tags_sorted(&self, pattern: &str) -> Result<Vec<String>>;

    /// Get diff for a specific path
    fn diff_path(&self, base_ref: &str, path: &Path) -> Result<String>;

    /// Get commit log between base and HEAD
    fn log(&self, base_ref: &str, path: Option<&Path>) -> Result<String>;

    /// Check if a commit with message matching the pattern exists
    fn has_commit_matching(&self, pattern: &str) -> Result<bool>;

    /// Find commit hash by message pattern (returns first match)
    fn find_commit_by_message(&self, pattern: &str) -> Result<Option<String>>;

    /// Get diff for a specific commit vs its parent
    fn diff_commit(&self, commit: &str) -> Result<String>;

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
}
