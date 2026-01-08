//! Real GitHub CLI operations using subprocess calls

use super::super::GithubOps;
use miette::{IntoDiagnostic, Result, bail};
use std::path::PathBuf;
use std::process::Command;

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
