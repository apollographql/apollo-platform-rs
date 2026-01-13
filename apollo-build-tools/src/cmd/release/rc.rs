//! Create an RC release
//!
//! This command triggers the release-rc workflow which creates the RC branch,
//! runs CI, and then tags the release if CI passes.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use std::collections::HashSet;
use std::io::IsTerminal;

/// Create an RC release for testing
///
/// This triggers the release-rc workflow which:
/// 1. Creates the RC branch with version updates
/// 2. Runs CI on the RC branch
/// 3. If CI passes, creates and pushes RC tags
#[derive(Args)]
pub(crate) struct RcCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without triggering the workflow
    #[arg(long)]
    pub dry_run: bool,
}

impl RcCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match select_release_for_rc(ctx)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release rc <BRANCH>"),
            },
        };

        // Normalize branch name - strip -rc suffix if present
        let base_branch = branch.strip_suffix("-rc").unwrap_or(&branch).to_string();

        let info = ReleaseBranchInfo::parse(&base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - workflow will not be triggered".yellow()
            );
            println!();
        }

        // Verify release branch exists
        ctx.git.fetch()?;
        if !ctx.git.remote_branch_exists(&info.branch_name)? {
            bail!(
                "Release branch '{}' does not exist on origin.\n\
                 Run `release start` first to create it.",
                info.branch_name
            );
        }

        let rc_number = info.next_rc_number(&*ctx.git)?;

        println!("Creating RC.{} for: {}", rc_number, info.branch_name.cyan());
        println!();

        if self.dry_run {
            println!(
                "{} Would trigger release-rc workflow for {}",
                "[dry-run]".yellow(),
                info.branch_name.cyan()
            );
            return Ok(());
        }

        println!("Triggering release-rc workflow...");
        ctx.github
            .workflow_run("release-rc.yml", &[("branch", &info.branch_name)])?;

        println!();
        println!("{}", "RC workflow triggered!".green().bold());
        println!();
        println!("The workflow will:");
        println!("  1. Create RC branch with -rc.{} versions", rc_number);
        println!("  2. Run CI on the RC branch");
        println!("  3. If CI passes, create and push RC tags");
        println!();
        let actions_url = ctx
            .github
            .repo_url()?
            .map(|url| format!("{}/actions", url))
            .unwrap_or_else(|| "https://github.com/<owner>/<repo>/actions".to_string());
        println!("Monitor progress at: {}", actions_url.cyan());

        Ok(())
    }
}

/// Select a release branch for RC creation with status info
fn select_release_for_rc(ctx: &Context) -> Result<Option<String>> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }

    // Fetch latest remote refs including tags
    let _ = ctx.git.fetch();

    // Collect release branches from both local and remote
    let local_branches = ctx.git.branches("release/*")?;
    let remote_branches = ctx.git.remote_branches("release/*")?;

    // Combine and dedupe, filtering out -rc and -final branches
    let mut branches: HashSet<String> = HashSet::new();
    for branch in local_branches.into_iter().chain(remote_branches) {
        if !branch.ends_with("-rc") && !branch.ends_with("-final") {
            branches.insert(branch);
        }
    }

    if branches.is_empty() {
        bail!("No release branches found. Create one with: release start <CRATE>");
    }

    // Get RC count for each release
    let mut release_info: Vec<(String, u32)> = Vec::new();

    for branch in &branches {
        if let Some(info) = ReleaseBranchInfo::parse(branch) {
            // next_rc_number returns the NEXT number, so current count is N-1
            let next_rc = info.next_rc_number(&*ctx.git).unwrap_or(1);
            let existing_rc_count = next_rc.saturating_sub(1);
            release_info.push((branch.clone(), existing_rc_count));
        }
    }

    // Sort by branch name
    release_info.sort_by(|a, b| a.0.cmp(&b.0));

    // Build display items with RC count
    let items: Vec<String> = release_info
        .iter()
        .map(|(branch, rc_count)| {
            if *rc_count > 0 {
                format!("{} (rc.{} exists)", branch, rc_count)
            } else {
                format!("{} (no RC yet)", branch)
            }
        })
        .collect();

    let selection = dialoguer::FuzzySelect::new()
        .with_prompt("Select a release to create RC")
        .items(&items)
        .default(0)
        .interact_opt()
        .map_err(|e| miette::miette!("Selection cancelled: {}", e))?;

    match selection {
        Some(idx) => Ok(Some(release_info[idx].0.clone())),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(git: FakeGitOps, github: FakeGithubOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_rc_invalid_branch_name() {
        let git = FakeGitOps::new();
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = RcCmd {
            branch: Some("not-a-release-branch".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch")
        );
    }

    #[test]
    fn test_rc_branch_not_on_remote() {
        let git = FakeGitOps::new();
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = RcCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("does not exist"));
    }

    #[test]
    fn test_rc_dry_run() {
        let git = FakeGitOps::new().with_remote_branches(vec!["release/my-crate@1.0.0"]);
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = RcCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: true,
        };

        // Should succeed in dry-run mode without triggering workflow
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_rc_cmd_parses_branch() {
        let cmd = RcCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, semver::Version::new(0, 2, 0));
    }

    #[test]
    fn test_rc_cmd_normalizes_rc_suffix() {
        // If user passes the RC branch name, strip the suffix
        let branch = "release/apollo-errors@0.2.0-rc";
        let base_branch = branch.strip_suffix("-rc").unwrap_or(branch);
        assert_eq!(base_branch, "release/apollo-errors@0.2.0");

        let info = ReleaseBranchInfo::parse(base_branch).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
    }

    #[test]
    fn test_rc_cmd_branch_without_suffix() {
        let branch = "release/apollo-errors@0.2.0";
        let base_branch = branch.strip_suffix("-rc").unwrap_or(branch);
        assert_eq!(base_branch, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_next_rc_number_first_rc() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new();

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 1);
    }

    #[test]
    fn test_next_rc_number_increments() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors-v0.2.0-rc.1",
            "apollo-errors-v0.2.0-rc.2",
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 3);
    }
}
