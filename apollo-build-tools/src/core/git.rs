//! Git operations
//!
//! This module provides git operations for the build tools.
//! Functions delegate to the `GitOps` trait implementation for testability.

use super::services::{GitOps, RealGitOps};
use colored::Colorize;
use miette::Result;
use std::path::Path;

/// Create a real git operations instance for the given workspace
fn git_ops(workspace_root: &Path) -> RealGitOps {
    RealGitOps::new(workspace_root.to_path_buf())
}

/// Get diff between a base ref and current working tree
pub(crate) fn get_diff(workspace_root: &Path, base_ref: &str) -> Result<String> {
    git_ops(workspace_root).diff(base_ref)
}

/// Get diff for a specific path
pub(crate) fn get_diff_for_path(
    workspace_root: &Path,
    base_ref: &str,
    path: &Path,
) -> Result<String> {
    git_ops(workspace_root).diff_path(base_ref, path)
}

/// Get commit log between base and HEAD
pub(crate) fn get_commits(
    workspace_root: &Path,
    base_ref: &str,
    path: Option<&Path>,
) -> Result<String> {
    git_ops(workspace_root).log(base_ref, path)
}

/// Check for uncommitted changes
pub(crate) fn has_uncommitted_changes(workspace_root: &Path) -> Result<bool> {
    let status = git_ops(workspace_root).status_porcelain()?;
    Ok(!status.is_empty())
}

/// Get release tags for a crate
pub(crate) fn get_release_tags(workspace_root: &Path, crate_name: &str) -> Result<Vec<String>> {
    let pattern = format!("{}@*", crate_name);
    let mut tags = git_ops(workspace_root).tags(&pattern)?;
    tags.sort();
    Ok(tags)
}

/// Get the latest release tag for a crate
pub(crate) fn get_latest_tag(workspace_root: &Path, crate_name: &str) -> Result<Option<String>> {
    let tags = get_release_tags(workspace_root, crate_name)?;
    Ok(tags.last().cloned())
}

/// List tags matching a pattern
pub(crate) fn list_tags(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    git_ops(workspace_root).tags(pattern)
}

/// Stage a file
pub(crate) fn add_file(workspace_root: &Path, path: &Path) -> Result<()> {
    git_ops(workspace_root).add(path)
}

/// Get changed files between base and HEAD
pub(crate) fn get_changed_files(workspace_root: &Path, base_ref: &str) -> Result<Vec<String>> {
    git_ops(workspace_root).changed_files(base_ref)
}

/// Push current branch to origin
pub(crate) fn push_branch(workspace_root: &Path, dry_run: bool) -> Result<()> {
    git_ops(workspace_root).push(dry_run)
}

/// Force push current branch to origin (used for ephemeral branches like RC)
pub(crate) fn force_push_branch(workspace_root: &Path, dry_run: bool) -> Result<()> {
    git_ops(workspace_root).force_push(dry_run)
}

/// Create a new branch and switch to it
pub(crate) fn create_branch(workspace_root: &Path, name: &str) -> Result<()> {
    git_ops(workspace_root).create_branch(name)
}

/// Switch to an existing branch
pub(crate) fn checkout_branch(workspace_root: &Path, name: &str) -> Result<()> {
    git_ops(workspace_root).checkout(name)
}

/// Check if a branch exists locally
pub(crate) fn branch_exists(workspace_root: &Path, name: &str) -> Result<bool> {
    git_ops(workspace_root).branch_exists(name)
}

/// List local branches matching a pattern
pub(crate) fn list_branches(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    git_ops(workspace_root).branches(pattern)
}

/// List remote branches matching a pattern
pub(crate) fn list_remote_branches(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    git_ops(workspace_root).remote_branches(pattern)
}

/// Fetch a branch from origin and create local tracking branch
pub(crate) fn fetch_branch(workspace_root: &Path, name: &str) -> Result<()> {
    git_ops(workspace_root).fetch_branch(name)
}

/// Check if a branch exists on the remote
pub(crate) fn remote_branch_exists(workspace_root: &Path, name: &str) -> Result<bool> {
    git_ops(workspace_root).remote_branch_exists(name)
}

/// Fetch all refs from origin
pub(crate) fn fetch_origin(workspace_root: &Path) -> Result<()> {
    git_ops(workspace_root).fetch()
}

/// Stage all changes
pub(crate) fn add_all(workspace_root: &Path) -> Result<()> {
    git_ops(workspace_root).add_all()
}

/// Ensure git user is configured for commits.
/// Uses `github-actions[bot]` as the default user in CI environments.
pub(crate) fn ensure_git_user_configured(workspace_root: &Path) -> Result<()> {
    let ops = git_ops(workspace_root);
    if ops.config_get("user.name")?.is_none() {
        ops.config_set("user.name", "github-actions[bot]")?;
    }
    if ops.config_get("user.email")?.is_none() {
        ops.config_set("user.email", "github-actions[bot]@users.noreply.github.com")?;
    }
    Ok(())
}

/// Create a commit with the given message
pub(crate) fn commit(workspace_root: &Path, message: &str) -> Result<()> {
    git_ops(workspace_root).commit(message)
}

/// Create an empty commit (useful to trigger CI)
pub(crate) fn commit_empty(workspace_root: &Path, message: &str) -> Result<()> {
    git_ops(workspace_root).commit_empty(message)
}

/// Check if a tag exists locally
pub(crate) fn tag_exists(workspace_root: &Path, tag: &str) -> Result<bool> {
    git_ops(workspace_root).tag_exists(tag)
}

/// Create a local tag (does not push)
pub(crate) fn create_tag(workspace_root: &Path, tag: &str) -> Result<()> {
    git_ops(workspace_root).create_tag(tag)
}

/// Push a tag to origin
pub(crate) fn push_tag(workspace_root: &Path, tag: &str, dry_run: bool) -> Result<()> {
    git_ops(workspace_root).push_tag(tag, dry_run)
}

/// Create and push a tag (convenience function)
pub(crate) fn create_and_push_tag(workspace_root: &Path, tag: &str, dry_run: bool) -> Result<()> {
    create_tag(workspace_root, tag)?;
    push_tag(workspace_root, tag, dry_run)?;
    Ok(())
}

/// Merge a source branch into the current branch (regular merge, not squash)
///
/// This preserves history from the source branch, which is important for
/// the final branch where changelog curation needs to be preserved.
pub(crate) fn merge_branch(workspace_root: &Path, source: &str, message: &str) -> Result<()> {
    git_ops(workspace_root).merge(source, message)
}

/// Delete a local branch
pub(crate) fn delete_branch(workspace_root: &Path, name: &str) -> Result<()> {
    git_ops(workspace_root).delete_branch(name)
}

/// Delete a remote branch
pub(crate) fn delete_remote_branch(workspace_root: &Path, name: &str, dry_run: bool) -> Result<()> {
    git_ops(workspace_root).delete_remote_branch(name, dry_run)
}

/// Get the current branch name
pub(crate) fn current_branch(workspace_root: &Path) -> Result<String> {
    git_ops(workspace_root).current_branch()
}

/// Configure git to resolve dependencies from local workspace
///
/// Sets up git URL rewriting so that git+tag dependencies resolve
/// from the local workspace instead of fetching from GitHub.
/// This is necessary during CI builds where tags haven't been pushed yet.
pub(crate) fn configure_local_deps_redirect(workspace_root: &Path, repo_url: &str) -> Result<()> {
    use miette::IntoDiagnostic;

    let workspace_path = workspace_root
        .canonicalize()
        .into_diagnostic()?
        .to_string_lossy()
        .to_string();

    let local_url = format!("file://{}", workspace_path);
    git_ops(workspace_root).configure_url_redirect(&local_url, repo_url)
}

/// Create local tags and configure git redirect for dependency resolution.
///
/// This is used during release to allow cargo to resolve git+tag dependencies
/// from the local workspace before tags are pushed to GitHub.
///
/// Returns the list of tags that were created.
pub(crate) fn create_local_tags_for_deps(
    workspace_root: &Path,
    tags: &[String],
    repo_url: &str,
) -> Result<Vec<String>> {
    let mut created_tags = Vec::new();

    println!(
        "{}",
        "Creating local tags for dependency resolution:".bold()
    );
    for tag in tags {
        if tag_exists(workspace_root, tag)? {
            println!("  {} (exists)", tag.dimmed());
        } else {
            println!("  {}", tag.cyan());
            create_tag(workspace_root, tag)?;
            created_tags.push(tag.clone());
        }
    }

    configure_local_deps_redirect(workspace_root, repo_url)?;

    Ok(created_tags)
}

/// Push a ref directly to origin as a new branch (without modifying local state)
pub(crate) fn push_ref_as_branch(
    workspace_root: &Path,
    git_ref: &str,
    branch_name: &str,
    dry_run: bool,
) -> Result<()> {
    git_ops(workspace_root).push_ref_as_branch(git_ref, branch_name, dry_run)
}
