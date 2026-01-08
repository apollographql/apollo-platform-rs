//! Real implementations of service traits
//!
//! These implementations use actual subprocess calls and file I/O.

use super::{CargoOps, EnvOps, FileOps, GithubOps, GitOps};
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Real git operations using subprocess calls
pub struct RealGitOps {
    workspace_root: PathBuf,
}

impl RealGitOps {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }

    fn run(&self, args: &[&str]) -> Result<std::process::Output> {
        Command::new("git")
            .args(args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()
    }

    fn run_check(&self, args: &[&str], context: &str) -> Result<()> {
        let output = self.run(args)?;
        if !output.status.success() {
            bail!("{}: {}", context, String::from_utf8_lossy(&output.stderr));
        }
        Ok(())
    }

    fn ensure_user_configured(&self) -> Result<()> {
        // Check if user.name is configured
        if self.config_get("user.name")?.is_none() {
            self.config_set("user.name", "github-actions[bot]")?;
        }
        // Check if user.email is configured
        if self.config_get("user.email")?.is_none() {
            self.config_set("user.email", "github-actions[bot]@users.noreply.github.com")?;
        }
        Ok(())
    }
}

impl GitOps for RealGitOps {
    fn diff(&self, base_ref: &str) -> Result<String> {
        let output = self.run(&["diff", base_ref])?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn diff_path(&self, base_ref: &str, path: &Path) -> Result<String> {
        let path_str = path.to_string_lossy();
        let output = self.run(&["diff", base_ref, "--", &path_str])?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn log(&self, base_ref: &str, path: Option<&Path>) -> Result<String> {
        let range = format!("{}..HEAD", base_ref);
        let output = match path {
            Some(p) => {
                let path_str = p.to_string_lossy();
                Command::new("git")
                    .args(["log", "--oneline", &range, "--", &path_str])
                    .current_dir(&self.workspace_root)
                    .output()
                    .into_diagnostic()?
            }
            None => self.run(&["log", "--oneline", &range])?,
        };
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn status_porcelain(&self) -> Result<String> {
        let output = self.run(&["status", "--porcelain"])?;
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn tags(&self, pattern: &str) -> Result<Vec<String>> {
        let output = self.run(&["tag", "-l", pattern])?;
        if !output.status.success() {
            bail!(
                "Failed to list tags: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect())
    }

    fn branches(&self, pattern: &str) -> Result<Vec<String>> {
        let output = self.run(&["branch", "--list", pattern])?;
        if !output.status.success() {
            bail!(
                "Failed to list branches: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|l| l.trim().trim_start_matches("* ").to_string())
            .filter(|l| !l.is_empty())
            .collect())
    }

    fn remote_branches(&self, pattern: &str) -> Result<Vec<String>> {
        let remote_pattern = format!("origin/{}", pattern);
        let output = self.run(&["branch", "-r", "--list", &remote_pattern])?;
        if !output.status.success() {
            bail!(
                "Failed to list remote branches: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(|l| l.trim().trim_start_matches("origin/").to_string())
            .filter(|l| !l.is_empty() && !l.contains("HEAD"))
            .collect())
    }

    fn current_branch(&self) -> Result<String> {
        let output = self.run(&["rev-parse", "--abbrev-ref", "HEAD"])?;
        if !output.status.success() {
            bail!(
                "Failed to get current branch: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn branch_exists(&self, name: &str) -> Result<bool> {
        let output = self.run(&["branch", "--list", name])?;
        Ok(!output.stdout.is_empty())
    }

    fn remote_branch_exists(&self, name: &str) -> Result<bool> {
        let output = self.run(&["ls-remote", "--heads", "origin", name])?;
        Ok(!output.stdout.is_empty())
    }

    fn tag_exists(&self, tag: &str) -> Result<bool> {
        let output = self.run(&["tag", "-l", tag])?;
        Ok(!output.stdout.is_empty())
    }

    fn changed_files(&self, base_ref: &str) -> Result<Vec<String>> {
        let output = self.run(&["diff", "--name-only", base_ref])?;
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(String::from)
            .collect())
    }

    fn config_get(&self, key: &str) -> Result<Option<String>> {
        let output = self.run(&["config", key])?;
        if output.stdout.is_empty() {
            Ok(None)
        } else {
            Ok(Some(
                String::from_utf8_lossy(&output.stdout).trim().to_string(),
            ))
        }
    }

    fn checkout(&self, branch: &str) -> Result<()> {
        self.run_check(&["checkout", branch], &format!("Failed to checkout '{}'", branch))
    }

    fn create_branch(&self, name: &str) -> Result<()> {
        self.run_check(
            &["checkout", "-b", name],
            &format!("Failed to create branch '{}'", name),
        )
    }

    fn delete_branch(&self, name: &str) -> Result<()> {
        self.run_check(
            &["branch", "-D", name],
            &format!("Failed to delete branch '{}'", name),
        )
    }

    fn add(&self, path: &Path) -> Result<()> {
        let path_str = path.to_string_lossy();
        self.run_check(&["add", &path_str], "Failed to stage file")
    }

    fn add_all(&self) -> Result<()> {
        self.run_check(&["add", "-A"], "Failed to stage changes")
    }

    fn commit(&self, message: &str) -> Result<()> {
        self.ensure_user_configured()?;
        self.run_check(&["commit", "-m", message], "Failed to commit")
    }

    fn commit_empty(&self, message: &str) -> Result<()> {
        self.ensure_user_configured()?;
        self.run_check(
            &["commit", "--allow-empty", "-m", message],
            "Failed to create empty commit",
        )
    }

    fn create_tag(&self, tag: &str) -> Result<()> {
        self.run_check(&["tag", tag], &format!("Failed to create tag '{}'", tag))
    }

    fn merge(&self, source: &str, message: &str) -> Result<()> {
        self.run_check(
            &["merge", "--no-ff", "-m", message, source],
            &format!("Failed to merge '{}'", source),
        )
    }

    fn config_set(&self, key: &str, value: &str) -> Result<()> {
        self.run_check(&["config", key, value], "Failed to set git config")
    }

    fn fetch(&self) -> Result<()> {
        self.run_check(&["fetch", "origin"], "Failed to fetch from origin")
    }

    fn fetch_branch(&self, name: &str) -> Result<()> {
        let refspec = format!("{}:{}", name, name);
        self.run_check(
            &["fetch", "origin", &refspec],
            &format!("Failed to fetch branch '{}'", name),
        )
    }

    fn push(&self, dry_run: bool) -> Result<()> {
        if dry_run {
            println!("  {} git push -u origin HEAD", "[dry-run]".yellow());
            return Ok(());
        }
        let output = self.run(&["push", "-u", "origin", "HEAD"])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if !stderr.contains("Everything up-to-date") {
                bail!("Failed to push: {}", stderr);
            }
        }
        Ok(())
    }

    fn force_push(&self, dry_run: bool) -> Result<()> {
        if dry_run {
            println!("  {} git push -u origin HEAD --force", "[dry-run]".yellow());
            return Ok(());
        }
        self.run_check(
            &["push", "-u", "origin", "HEAD", "--force"],
            "Failed to force push",
        )
    }

    fn push_tag(&self, tag: &str, dry_run: bool) -> Result<()> {
        if dry_run {
            println!("  {} git push origin {}", "[dry-run]".yellow(), tag);
            return Ok(());
        }
        self.run_check(
            &["push", "origin", tag],
            &format!("Failed to push tag '{}'", tag),
        )
    }

    fn delete_remote_branch(&self, name: &str, dry_run: bool) -> Result<()> {
        if dry_run {
            println!(
                "  {} git push origin --delete {}",
                "[dry-run]".yellow(),
                name
            );
            return Ok(());
        }
        let output = self.run(&["push", "origin", "--delete", name])?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // Ignore error if remote branch doesn't exist
            if !stderr.contains("remote ref does not exist") {
                bail!("Failed to delete remote branch '{}': {}", name, stderr);
            }
        }
        Ok(())
    }

    fn push_ref_as_branch(&self, git_ref: &str, branch_name: &str, dry_run: bool) -> Result<()> {
        let refspec = format!("{}:refs/heads/{}", git_ref, branch_name);
        if dry_run {
            println!("  {} git push origin {}", "[dry-run]".yellow(), refspec);
            return Ok(());
        }
        self.run_check(
            &["push", "origin", &refspec],
            &format!("Failed to push {} as branch '{}'", git_ref, branch_name),
        )
    }

    fn configure_url_redirect(&self, local_url: &str, remote_url: &str) -> Result<()> {
        let key = format!("url.{}.insteadOf", local_url);
        self.run_check(
            &["config", "--global", &key, remote_url],
            "Failed to configure git redirect",
        )
    }
}

/// Real cargo operations using subprocess calls
pub struct RealCargoOps {
    workspace_root: PathBuf,
}

impl RealCargoOps {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }
}

impl CargoOps for RealCargoOps {
    fn update_lockfile(&self) -> Result<()> {
        let output = Command::new("cargo")
            .args(["update", "--workspace"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to update Cargo.lock: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }

    fn publish(&self, crate_name: &str, registry: &str, dry_run: bool) -> Result<()> {
        let mut args = vec!["publish", "--registry", registry, "-p", crate_name];

        if dry_run {
            args.push("--dry-run");
        }

        let output = Command::new("cargo")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!(
                "Failed to publish crate '{}' to registry '{}': {}",
                crate_name,
                registry,
                String::from_utf8_lossy(&output.stderr)
            );
        }

        Ok(())
    }
}

/// Real GitHub CLI operations using subprocess calls
pub struct RealGithubOps {
    workspace_root: PathBuf,
}

impl RealGithubOps {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self { workspace_root }
    }
}

impl GithubOps for RealGithubOps {
    fn repo_url(&self) -> Result<Option<String>> {
        let output = Command::new("gh")
            .args(["repo", "view", "--json", "url", "-q", ".url"])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if output.status.success() {
            let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !url.is_empty() {
                return Ok(Some(url));
            }
        }
        Ok(None)
    }

    fn pr_view(&self, pr_number: Option<u32>) -> Result<String> {
        let mut args = vec!["pr", "view", "--json", "number,title,baseRefName,body,url"];

        let pr_arg = pr_number.map(|n| n.to_string());
        if let Some(ref n) = pr_arg {
            args.push(n);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            if stderr.contains("no pull requests found") || stderr.contains("Could not resolve") {
                bail!("No PR found for current branch. Create a PR first.");
            }
            bail!("Failed to get PR info: {}", stderr);
        }

        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    }

    fn pr_list(&self, base: &str, head: &str) -> Result<String> {
        let output = Command::new("gh")
            .args([
                "pr",
                "list",
                "--base",
                base,
                "--head",
                head,
                "--json",
                "number",
                "--jq",
                ".[0].number",
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            return Ok(String::new());
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn pr_create(&self, base: &str, head: &str, title: &str, body: &str) -> Result<String> {
        let output = Command::new("gh")
            .args([
                "pr", "create", "--base", base, "--head", head, "--title", title, "--body", body,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to create PR: {}", stderr);
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn workflow_run(&self, workflow: &str, inputs: &[(&str, &str)]) -> Result<()> {
        let mut args = vec!["workflow", "run", workflow];

        let input_args: Vec<String> = inputs.iter().map(|(k, v)| format!("{}={}", k, v)).collect();

        for input in &input_args {
            args.push("-f");
            args.push(input);
        }

        let output = Command::new("gh")
            .args(&args)
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!("Failed to trigger workflow: {}", stderr);
        }

        Ok(())
    }
}

/// Real file system operations
pub struct RealFileOps;

impl FileOps for RealFileOps {
    fn read(&self, path: &Path) -> Result<String> {
        std::fs::read_to_string(path).into_diagnostic()
    }

    fn write(&self, path: &Path, content: &str) -> Result<()> {
        std::fs::write(path, content).into_diagnostic()
    }

    fn exists(&self, path: &Path) -> bool {
        path.exists()
    }

    fn create_dir_all(&self, path: &Path) -> Result<()> {
        std::fs::create_dir_all(path).into_diagnostic()
    }

    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>> {
        let entries = std::fs::read_dir(path).into_diagnostic()?;
        entries
            .map(|entry| entry.map(|e| e.path()).into_diagnostic())
            .collect()
    }

    fn remove_file(&self, path: &Path) -> Result<()> {
        std::fs::remove_file(path).into_diagnostic()
    }
}

/// Real environment variable operations
pub struct RealEnvOps;

impl EnvOps for RealEnvOps {
    fn var(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
}
