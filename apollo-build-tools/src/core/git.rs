//! Git operations
//!
//! This module provides helper functions that combine multiple GitOps trait methods.
//! Simple operations should be called directly on ctx.git.

use super::services::GitOps;
use colored::Colorize;
use miette::Result;

/// Check for uncommitted changes
pub(crate) fn has_uncommitted_changes(git: &dyn GitOps) -> Result<bool> {
    let status = git.status_porcelain()?;
    Ok(!status.is_empty())
}

/// Get the latest release tag for a crate
pub(crate) fn get_latest_tag(git: &dyn GitOps, crate_name: &str) -> Result<Option<String>> {
    let pattern = format!("{}@*", crate_name);
    let mut tags = git.tags(&pattern)?;
    tags.sort();
    Ok(tags.last().cloned())
}

/// Ensure git user is configured for commits.
/// Uses `github-actions[bot]` as the default user in CI environments.
pub(crate) fn ensure_git_user_configured(git: &dyn GitOps) -> Result<()> {
    if git.config_get("user.name")?.is_none() {
        git.config_set("user.name", "github-actions[bot]")?;
    }
    if git.config_get("user.email")?.is_none() {
        git.config_set("user.email", "github-actions[bot]@users.noreply.github.com")?;
    }
    Ok(())
}

/// Create and push a tag (convenience function)
pub(crate) fn create_and_push_tag(git: &dyn GitOps, tag: &str, dry_run: bool) -> Result<()> {
    git.create_tag(tag)?;
    git.push_tag(tag, dry_run)?;
    Ok(())
}

/// Configure git to resolve dependencies from local workspace
///
/// Sets up git URL rewriting so that git+tag dependencies resolve
/// from the local workspace instead of fetching from GitHub.
/// This is necessary during CI builds where tags haven't been pushed yet.
pub(crate) fn configure_local_deps_redirect(
    git: &dyn GitOps,
    workspace_root: &std::path::Path,
    repo_url: &str,
) -> Result<()> {
    use miette::IntoDiagnostic;

    let workspace_path = workspace_root
        .canonicalize()
        .into_diagnostic()?
        .to_string_lossy()
        .to_string();

    let local_url = format!("file://{}", workspace_path);
    git.configure_url_redirect(&local_url, repo_url)
}

/// Create local tags and configure git redirect for dependency resolution.
///
/// This is used during release to allow cargo to resolve git+tag dependencies
/// from the local workspace before tags are pushed to GitHub.
///
/// Returns the list of tags that were created.
pub(crate) fn create_local_tags_for_deps(
    git: &dyn GitOps,
    workspace_root: &std::path::Path,
    tags: &[String],
    repo_url: &str,
) -> Result<Vec<String>> {
    let mut created_tags = Vec::new();

    println!(
        "{}",
        "Creating local tags for dependency resolution:".bold()
    );
    for tag in tags {
        if git.tag_exists(tag)? {
            println!("  {} (exists)", tag.dimmed());
        } else {
            println!("  {}", tag.cyan());
            git.create_tag(tag)?;
            created_tags.push(tag.clone());
        }
    }

    configure_local_deps_redirect(git, workspace_root, repo_url)?;

    Ok(created_tags)
}
