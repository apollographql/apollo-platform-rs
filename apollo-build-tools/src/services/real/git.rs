//! Real git operations using subprocess calls

use super::super::GitOps;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Real git operations using subprocess calls
pub(crate) struct RealGitOps {
    workspace_root: PathBuf,
}

impl RealGitOps {
    pub(crate) fn new(workspace_root: PathBuf) -> Self {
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

    fn log_file_commit(&self, path: &Path) -> Result<Option<String>> {
        let path_str = path.to_string_lossy();
        let output = Command::new("git")
            .args([
                "log",
                "--follow",
                "--diff-filter=A",
                "--format=%H",
                "-1",
                "--",
                &path_str,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let hash = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if hash.is_empty() {
            Ok(None)
        } else {
            Ok(Some(hash))
        }
    }

    fn log_commit_message(&self, commit: &str) -> Result<String> {
        let output = self.run(&["log", "-1", "--format=%B", commit])?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn log_commit_subject(&self, commit: &str) -> Result<String> {
        let output = self.run(&["log", "-1", "--format=%s", commit])?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn log_commit_author_email(&self, commit: &str) -> Result<String> {
        let output = self.run(&["log", "-1", "--format=%ae", commit])?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn log_commit_author_name(&self, commit: &str) -> Result<String> {
        let output = self.run(&["log", "-1", "--format=%an", commit])?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn log_file_date(&self, path: &Path) -> Result<Option<String>> {
        let path_str = path.to_string_lossy();
        let output = Command::new("git")
            .args([
                "log",
                "--follow",
                "--diff-filter=A",
                "--format=%aI",
                "-1",
                "--",
                &path_str,
            ])
            .current_dir(&self.workspace_root)
            .output()
            .into_diagnostic()?;

        let date = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if date.is_empty() {
            Ok(None)
        } else {
            Ok(Some(date))
        }
    }

    fn log_commits(&self, base_ref: &str) -> Result<Vec<(String, String)>> {
        let range = format!("{}..HEAD", base_ref);
        let output = self.run(&["log", "--format=%H%n%B%n---COMMIT_SEPARATOR---", &range])?;

        if !output.status.success() {
            bail!(
                "Failed to get git log: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        for commit_block in stdout.split("---COMMIT_SEPARATOR---") {
            let commit_block = commit_block.trim();
            if commit_block.is_empty() {
                continue;
            }

            let mut lines = commit_block.lines();
            if let Some(hash) = lines.next() {
                let message: String = lines.collect::<Vec<_>>().join("\n");
                if !message.is_empty() {
                    commits.push((hash.to_string(), message));
                }
            }
        }

        Ok(commits)
    }

    fn log_commits_with_files(
        &self,
        base_ref: &str,
        limit: usize,
    ) -> Result<Vec<(String, String, Vec<String>)>> {
        let range = format!("{}..HEAD", base_ref);
        let mut output = self.run(&[
            "log",
            "--format=---COMMIT_START---%n%H%n%B---FILES_START---",
            "--name-only",
            &range,
        ])?;

        if !output.status.success() {
            // If the base doesn't exist, try without range
            let limit_str = format!("-{}", limit);
            output = self.run(&[
                "log",
                "--format=---COMMIT_START---%n%H%n%B---FILES_START---",
                "--name-only",
                &limit_str,
            ])?;

            if !output.status.success() {
                bail!(
                    "Failed to get git log: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let mut commits = Vec::new();

        for commit_block in stdout.split("---COMMIT_START---") {
            let commit_block = commit_block.trim();
            if commit_block.is_empty() {
                continue;
            }

            // Split into message part and files part
            let parts: Vec<&str> = commit_block.splitn(2, "---FILES_START---").collect();
            let message_part = parts[0].trim();
            let files_part = parts.get(1).map(|s| s.trim()).unwrap_or("");

            // First line is the hash
            let mut lines = message_part.lines();
            let hash = match lines.next() {
                Some(h) if h.len() >= 40 && h.chars().all(|c| c.is_ascii_hexdigit()) => h,
                _ => continue, // Skip if no valid hash
            };

            // Rest is the commit message
            let message: String = lines.collect::<Vec<_>>().join("\n").trim().to_string();
            if message.is_empty() {
                continue;
            }

            // Parse file names (non-empty lines)
            let files: Vec<String> = files_part
                .lines()
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();

            commits.push((hash.to_string(), message, files));
        }

        Ok(commits)
    }

    fn tags_sorted(&self, pattern: &str) -> Result<Vec<String>> {
        let output = self.run(&["tag", "-l", pattern, "--sort=-v:refname"])?;
        if !output.status.success() {
            return Ok(Vec::new());
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect())
    }

    fn diff_path(&self, base_ref: &str, path: &Path) -> Result<String> {
        let path_str = path.to_string_lossy();
        let output = self.run(&["diff", base_ref, "--", &path_str])?;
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

    fn head_sha(&self) -> Result<String> {
        let output = self.run(&["rev-parse", "HEAD"])?;
        if !output.status.success() {
            bail!(
                "Failed to resolve HEAD: {}",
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

    fn remote_branch_head(&self, name: &str) -> Result<Option<String>> {
        // The full ref name, because ls-remote also matches `name` as a suffix of longer ones.
        let output = self.run(&["ls-remote", "origin", &format!("refs/heads/{name}")])?;
        if !output.status.success() {
            bail!(
                "Failed to read '{name}' on origin: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .split_whitespace()
            .next()
            .map(String::from))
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

    fn show_file(&self, git_ref: &str, path: &str) -> Result<String> {
        let output = self.run(&["show", &format!("{git_ref}:{path}")])?;
        if !output.status.success() {
            bail!(
                "Failed to read {path} at {git_ref}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    fn show_file_if_exists(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let object = format!("{rev}:{path}");
        if !self.run(&["cat-file", "-e", &object])?.status.success() {
            let commit = format!("{rev}^{{commit}}");
            if !self
                .run(&["rev-parse", "--verify", "--quiet", &commit])?
                .status
                .success()
            {
                bail!("Unknown revision '{rev}'");
            }
            return Ok(None);
        }
        let output = self.run(&["show", &object])?;
        if !output.status.success() {
            bail!(
                "Failed to read '{object}': {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(Some(String::from_utf8_lossy(&output.stdout).into_owned()))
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
        self.run_check(
            &["checkout", branch],
            &format!("Failed to checkout '{}'", branch),
        )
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

    fn equivalent_commits(&self, upstream: &str, head: &str) -> Result<Vec<String>> {
        // `git cherry` marks commits whose patch upstream already has with `-`.
        let output = self.run(&["cherry", upstream, head])?;
        if !output.status.success() {
            bail!(
                "Failed to compare '{head}' with '{upstream}': {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| line.strip_prefix("- "))
            .map(String::from)
            .collect())
    }

    fn commits_not_in(&self, head: &str, excluded: &[String]) -> Result<Vec<String>> {
        let mut args = vec!["rev-list", head, "--not"];
        args.extend(excluded.iter().map(String::as_str));
        let output = self.run(&args)?;
        if !output.status.success() {
            bail!(
                "Failed to list the commits on '{head}': {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(String::from)
            .collect())
    }

    fn merge_abort(&self) -> Result<()> {
        self.run_check(&["merge", "--abort"], "Failed to abort merge")
    }

    fn conflicted_paths(&self) -> Result<Vec<String>> {
        let output = self.run(&["diff", "--name-only", "--diff-filter=U"])?;
        if !output.status.success() {
            bail!(
                "Failed to list conflicted paths: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(String::from)
            .collect())
    }

    fn config_set(&self, key: &str, value: &str) -> Result<()> {
        self.run_check(&["config", key, value], "Failed to set git config")
    }

    fn fetch(&self) -> Result<()> {
        // Release planning needs all release tags, including tags on release
        // commits that are not reachable from the fetched branches.
        self.run_check(
            &["fetch", "--prune", "--tags", "origin"],
            "Failed to fetch from origin",
        )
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
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn git(directory: &Path, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(directory)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .expect("run git");
        assert!(
            output.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn fetch_includes_release_tags_not_reachable_from_branches() {
        let directory = TestDirectory(std::env::temp_dir().join(format!(
            "apollo-fetch-tags-{}-{}",
            std::process::id(),
            rand::random::<u64>()
        )));
        std::fs::create_dir(&directory.0).unwrap();
        let origin = directory.0.join("origin");
        git(&directory.0, &["init", "--initial-branch=main", "origin"]);
        git(
            &origin,
            &["commit", "--allow-empty", "-m", "Initial commit"],
        );
        git(&directory.0, &["clone", "--no-local", "origin", "checkout"]);

        // Model a release commit retained only by its tag after branch deletion.
        git(&origin, &["checkout", "--detach"]);
        git(
            &origin,
            &["commit", "--allow-empty", "-m", "Release commit"],
        );
        let tag = "apollo-test@1.0.0";
        git(&origin, &["tag", tag]);
        git(&origin, &["checkout", "main"]);

        let checkout = directory.0.join("checkout");
        let service = RealGitOps::new(checkout.clone());
        git(&checkout, &["fetch", "--prune", "origin"]);
        assert!(service.tags("apollo-test@*").unwrap().is_empty());

        service.fetch().unwrap();

        assert_eq!(service.tags("apollo-test@*").unwrap(), vec![tag]);
    }
}
