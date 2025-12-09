//! Git operations

use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;
use std::process::Command;

/// Get diff between a base ref and current working tree
pub(crate) fn get_diff(workspace_root: &Path, base_ref: &str) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", base_ref])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Get diff for a specific path
pub(crate) fn get_diff_for_path(
    workspace_root: &Path,
    base_ref: &str,
    path: &Path,
) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", base_ref, "--"])
        .arg(path)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Get commit log between base and HEAD
pub(crate) fn get_commits(
    workspace_root: &Path,
    base_ref: &str,
    path: Option<&Path>,
) -> Result<String> {
    let range = format!("{}..HEAD", base_ref);
    let mut args = vec!["log", "--oneline", &range];

    let path_str;
    if let Some(p) = path {
        args.push("--");
        path_str = p.to_string_lossy().to_string();
        args.push(&path_str);
    }

    let output = Command::new("git")
        .args(&args)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Check for uncommitted changes
pub(crate) fn has_uncommitted_changes(workspace_root: &Path) -> Result<bool> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(!output.stdout.is_empty())
}

/// Get release tags for a crate
pub(crate) fn get_release_tags(workspace_root: &Path, crate_name: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["tag", "-l", &format!("{}@*", crate_name)])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    let tags = String::from_utf8_lossy(&output.stdout);
    let mut tag_list: Vec<String> = tags
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();

    tag_list.sort();
    Ok(tag_list)
}

/// Get the latest release tag for a crate
pub(crate) fn get_latest_tag(workspace_root: &Path, crate_name: &str) -> Result<Option<String>> {
    let tags = get_release_tags(workspace_root, crate_name)?;
    Ok(tags.last().cloned())
}

/// List tags matching a pattern
pub(crate) fn list_tags(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["tag", "-l", pattern])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to list tags: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let tags = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();

    Ok(tags)
}

/// Stage a file
pub(crate) fn add_file(workspace_root: &Path, path: &Path) -> Result<()> {
    let output = Command::new("git")
        .args(["add"])
        .arg(path)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to stage file: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Get changed files between base and HEAD
pub(crate) fn get_changed_files(workspace_root: &Path, base_ref: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["diff", "--name-only", base_ref])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    let files = String::from_utf8_lossy(&output.stdout);
    Ok(files.lines().map(String::from).collect())
}

/// Push current branch to origin
pub(crate) fn push_branch(workspace_root: &Path, dry_run: bool) -> Result<()> {
    if dry_run {
        println!("  {} git push -u origin HEAD", "[dry-run]".yellow());
        return Ok(());
    }

    let output = Command::new("git")
        .args(["push", "-u", "origin", "HEAD"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !stderr.contains("Everything up-to-date") {
            bail!("Failed to push: {}", stderr);
        }
    }

    Ok(())
}

/// Force push current branch to origin (used for ephemeral branches like RC)
pub(crate) fn force_push_branch(workspace_root: &Path, dry_run: bool) -> Result<()> {
    if dry_run {
        println!("  {} git push -u origin HEAD --force", "[dry-run]".yellow());
        return Ok(());
    }

    let output = Command::new("git")
        .args(["push", "-u", "origin", "HEAD", "--force"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Failed to force push: {}", stderr);
    }

    Ok(())
}

/// Create a new branch and switch to it
pub(crate) fn create_branch(workspace_root: &Path, name: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["checkout", "-b", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to create branch '{}': {}",
            name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Switch to an existing branch
pub(crate) fn checkout_branch(workspace_root: &Path, name: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["checkout", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to checkout branch '{}': {}",
            name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Check if a branch exists locally
pub(crate) fn branch_exists(workspace_root: &Path, name: &str) -> Result<bool> {
    let output = Command::new("git")
        .args(["branch", "--list", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(!output.stdout.is_empty())
}

/// List local branches matching a pattern
pub(crate) fn list_branches(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["branch", "--list", pattern])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to list branches: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let branches = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().trim_start_matches("* ").to_string())
        .filter(|l| !l.is_empty())
        .collect();

    Ok(branches)
}

/// List remote branches matching a pattern
pub(crate) fn list_remote_branches(workspace_root: &Path, pattern: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["branch", "-r", "--list", &format!("origin/{}", pattern)])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to list remote branches: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let branches = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().trim_start_matches("origin/").to_string())
        .filter(|l| !l.is_empty() && !l.contains("HEAD"))
        .collect();

    Ok(branches)
}

/// Fetch a branch from origin and create local tracking branch
pub(crate) fn fetch_branch(workspace_root: &Path, name: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["fetch", "origin", &format!("{}:{}", name, name)])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to fetch branch '{}': {}",
            name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Check if a branch exists on the remote
pub(crate) fn remote_branch_exists(workspace_root: &Path, name: &str) -> Result<bool> {
    let output = Command::new("git")
        .args(["ls-remote", "--heads", "origin", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(!output.stdout.is_empty())
}

/// Fetch all refs from origin
pub(crate) fn fetch_origin(workspace_root: &Path) -> Result<()> {
    let output = Command::new("git")
        .args(["fetch", "origin"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to fetch from origin: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Stage all changes
pub(crate) fn add_all(workspace_root: &Path) -> Result<()> {
    let output = Command::new("git")
        .args(["add", "-A"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to stage changes: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Ensure git user is configured for commits.
/// Uses `github-actions[bot]` as the default user in CI environments.
pub(crate) fn ensure_git_user_configured(workspace_root: &Path) -> Result<()> {
    // Check if user.name is already configured
    let name_check = Command::new("git")
        .args(["config", "user.name"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if name_check.stdout.is_empty() {
        // Configure default CI user
        Command::new("git")
            .args(["config", "user.name", "github-actions[bot]"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;
    }

    // Check if user.email is already configured
    let email_check = Command::new("git")
        .args(["config", "user.email"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if email_check.stdout.is_empty() {
        Command::new("git")
            .args([
                "config",
                "user.email",
                "github-actions[bot]@users.noreply.github.com",
            ])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;
    }

    Ok(())
}

/// Create a commit with the given message
pub(crate) fn commit(workspace_root: &Path, message: &str) -> Result<()> {
    // Ensure git user is configured before committing
    ensure_git_user_configured(workspace_root)?;

    let output = Command::new("git")
        .args(["commit", "-m", message])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to commit: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Create an empty commit (useful to trigger CI)
pub(crate) fn commit_empty(workspace_root: &Path, message: &str) -> Result<()> {
    // Ensure git user is configured before committing
    ensure_git_user_configured(workspace_root)?;

    let output = Command::new("git")
        .args(["commit", "--allow-empty", "-m", message])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to create empty commit: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Check if a tag exists locally
pub(crate) fn tag_exists(workspace_root: &Path, tag: &str) -> Result<bool> {
    let output = Command::new("git")
        .args(["tag", "-l", tag])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(!output.stdout.is_empty())
}

/// Create a local tag (does not push)
pub(crate) fn create_tag(workspace_root: &Path, tag: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["tag", tag])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to create tag '{}': {}",
            tag,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Push a tag to origin
pub(crate) fn push_tag(workspace_root: &Path, tag: &str, dry_run: bool) -> Result<()> {
    if dry_run {
        println!("  {} git push origin {}", "[dry-run]".yellow(), tag);
        return Ok(());
    }

    let output = Command::new("git")
        .args(["push", "origin", tag])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to push tag '{}': {}",
            tag,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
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
    let output = Command::new("git")
        .args(["merge", "--no-ff", "-m", message, source])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to merge '{}': {}",
            source,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Delete a local branch
pub(crate) fn delete_branch(workspace_root: &Path, name: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["branch", "-D", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to delete branch '{}': {}",
            name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}

/// Delete a remote branch
pub(crate) fn delete_remote_branch(workspace_root: &Path, name: &str, dry_run: bool) -> Result<()> {
    if dry_run {
        println!(
            "  {} git push origin --delete {}",
            "[dry-run]".yellow(),
            name
        );
        return Ok(());
    }

    let output = Command::new("git")
        .args(["push", "origin", "--delete", name])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Ignore error if remote branch doesn't exist
        if !stderr.contains("remote ref does not exist") {
            bail!("Failed to delete remote branch '{}': {}", name, stderr);
        }
    }

    Ok(())
}

/// Get the current branch name
pub(crate) fn current_branch(workspace_root: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to get current branch: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Configure git to resolve dependencies from local workspace
///
/// Sets up git URL rewriting so that git+tag dependencies resolve
/// from the local workspace instead of fetching from GitHub.
/// This is necessary during CI builds where tags haven't been pushed yet.
pub(crate) fn configure_local_deps_redirect(workspace_root: &Path, repo_url: &str) -> Result<()> {
    let workspace_path = workspace_root
        .canonicalize()
        .into_diagnostic()?
        .to_string_lossy()
        .to_string();

    let local_url = format!("file://{}", workspace_path);

    let output = Command::new("git")
        .args([
            "config",
            "--global",
            &format!("url.{}.insteadOf", local_url),
            repo_url,
        ])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("Failed to configure git redirect: {}", stderr);
    }

    Ok(())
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
    use colored::Colorize;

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
    let refspec = format!("{}:refs/heads/{}", git_ref, branch_name);

    if dry_run {
        println!("  {} git push origin {}", "[dry-run]".yellow(), refspec);
        return Ok(());
    }

    let output = Command::new("git")
        .args(["push", "origin", &refspec])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to push {} as branch '{}': {}",
            git_ref,
            branch_name,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    Ok(())
}
