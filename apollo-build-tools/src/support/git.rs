//! Git operations
//!
//! This module provides helper functions that combine multiple GitOps trait methods.
//! Simple operations should be called directly on ctx.git.

use crate::services::GitOps;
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
