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

    /// Read a file as it exists at `rev`, or `None` if `rev` has no such file
    fn show_file_if_exists(&self, rev: &str, path: &str) -> Result<Option<String>>;

    /// Commits on `head` but not `upstream` whose change `upstream` already contains,
    /// compared by patch ID (the change itself, not the commit message)
    fn equivalent_commits(&self, upstream: &str, head: &str) -> Result<Vec<String>>;

    /// Commits reachable from `head` but from none of `excluded`, newest first
    fn commits_not_in(&self, head: &str, excluded: &[String]) -> Result<Vec<String>>;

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

    /// Get the full commit hash HEAD points at
    fn head_sha(&self) -> Result<String>;

    /// Check if local branch exists
    fn branch_exists(&self, name: &str) -> Result<bool>;

    /// Check if remote branch exists
    fn remote_branch_exists(&self, name: &str) -> Result<bool>;

    /// The commit branch `name` points at on origin, or `None` when origin has no such branch
    fn remote_branch_head(&self, name: &str) -> Result<Option<String>>;

    /// Check if tag exists
    fn tag_exists(&self, tag: &str) -> Result<bool>;

    /// Get changed files between base ref and HEAD
    fn changed_files(&self, base_ref: &str) -> Result<Vec<String>>;

    /// Read a file's content at a ref, with `path` relative to the repository root
    fn show_file(&self, git_ref: &str, path: &str) -> Result<String>;

    /// Get git config value
    fn config_get(&self, key: &str) -> Result<Option<String>>;

    // Mutation operations (write)

    /// Checkout an existing branch or commit
    fn checkout(&self, branch: &str) -> Result<()>;

    /// Create and checkout new branch
    fn create_branch(&self, name: &str) -> Result<()>;

    /// Delete local branch
    fn delete_branch(&self, name: &str) -> Result<()>;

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

    /// Abandon an in-progress merge, restoring the pre-merge state
    fn merge_abort(&self) -> Result<()>;

    /// Paths with unresolved merge conflicts; empty when no merge is in conflict
    fn conflicted_paths(&self) -> Result<Vec<String>>;

    /// Set git config value
    fn config_set(&self, key: &str, value: &str) -> Result<()>;

    // Remote operations

    /// Fetch from origin, including all tags, and prune stale remote branches.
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
}
