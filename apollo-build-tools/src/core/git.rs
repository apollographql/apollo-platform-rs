//! Git operations

use miette::{bail, IntoDiagnostic, Result};
use std::path::Path;
use std::process::Command;

/// Get diff between a base ref and current working tree
pub fn get_diff(workspace_root: &Path, base_ref: &str) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", base_ref])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Get diff for a specific path
pub fn get_diff_for_path(workspace_root: &Path, base_ref: &str, path: &Path) -> Result<String> {
    let output = Command::new("git")
        .args(["diff", base_ref, "--"])
        .arg(path)
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

/// Get commit log between base and HEAD
pub fn get_commits(workspace_root: &Path, base_ref: &str, path: Option<&Path>) -> Result<String> {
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
pub fn has_uncommitted_changes(workspace_root: &Path) -> Result<bool> {
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    Ok(!output.stdout.is_empty())
}

/// Get release tags for a crate
pub fn get_release_tags(workspace_root: &Path, crate_name: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["tag", "-l", &format!("{}-v*", crate_name)])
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
pub fn get_latest_tag(workspace_root: &Path, crate_name: &str) -> Result<Option<String>> {
    let tags = get_release_tags(workspace_root, crate_name)?;
    Ok(tags.last().cloned())
}

/// Stage a file
pub fn add_file(workspace_root: &Path, path: &Path) -> Result<()> {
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
pub fn get_changed_files(workspace_root: &Path, base_ref: &str) -> Result<Vec<String>> {
    let output = Command::new("git")
        .args(["diff", "--name-only", base_ref])
        .current_dir(workspace_root)
        .output()
        .into_diagnostic()?;

    let files = String::from_utf8_lossy(&output.stdout);
    Ok(files.lines().map(String::from).collect())
}

/// Push current branch to origin
pub fn push_branch(workspace_root: &Path) -> Result<()> {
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
