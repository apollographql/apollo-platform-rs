//! Create an RC release
//!
//! This command triggers the release-rc workflow which creates the RC branch,
//! runs CI, and then tags the release if CI passes.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::interactive::{Interactivity, MissingAnswers};
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use std::collections::HashSet;

/// Create an RC release for testing
///
/// This triggers the release-rc workflow which:
/// 1. Creates the RC branch with version updates
/// 2. Runs CI on the RC branch
/// 3. If CI passes, creates and pushes RC tags
#[derive(Args)]
pub(crate) struct RcCmd {
    /// Release branch name (e.g. release/jolly-farmer)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without triggering the workflow
    #[arg(long)]
    pub dry_run: bool,
}

impl RcCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        if Interactivity::detect(ctx, false).can_prompt() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx)
        }
    }

    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, outro, outro_cancel, spinner};

        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match self.select_release_for_rc(ctx)? {
                Some(b) => b,
                None => {
                    bail!("No branch specified. Usage: release rc <BRANCH>");
                }
            },
        };

        let info = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        intro(format!("Create RC: {}", info.branch_name)).into_diagnostic()?;

        if self.dry_run {
            log::warning("[dry-run] No changes will be made").into_diagnostic()?;
        }

        // Verify release branch exists
        let sp = spinner();
        sp.start("Checking release branch...");
        ctx.git.fetch()?;

        if !ctx.git.remote_branch_exists(&info.branch_name)? {
            sp.stop("Branch not found");
            outro_cancel(format!(
                "Release branch '{}' does not exist. Run `release start` first.",
                info.branch_name
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        sp.stop("Found branch");

        if self.dry_run {
            outro("Dry run complete").into_diagnostic()?;
            return Ok(());
        }

        // Trigger workflow
        let sp = spinner();
        sp.start("Triggering workflow...");
        ctx.github
            .workflow_run("release-rc.yml", &[("release", info.slug())])?;
        sp.stop("Workflow triggered");

        let actions_url = ctx
            .github
            .repo_url()?
            .map(|url| format!("{}/actions", url))
            .unwrap_or_else(|| "https://github.com/<owner>/<repo>/actions".to_string());

        let next_steps = format!(
            "The workflow will:\n\
             │\n\
             │  1. Create RC branch with bumped versions\n\
             │  2. Run CI on the RC branch\n\
             │  3. If CI passes, create and push RC tags\n\
             │\n\
             │  Monitor: {}",
            actions_url
        );

        outro(next_steps).into_diagnostic()?;

        Ok(())
    }

    pub(super) fn run_non_interactive(&self, ctx: &Context) -> Result<()> {
        let branch = self
            .branch
            .as_ref()
            .ok_or_else(|| MissingAnswers::required("<BRANCH>"))?;

        let info = ReleaseBranchInfo::from_any_branch(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        ctx.git.fetch()?;
        if !ctx.git.remote_branch_exists(&info.branch_name)? {
            bail!(
                "Release branch '{}' does not exist on origin.\n\
                 Run `release start` first to create it.",
                info.branch_name
            );
        }

        println!("Triggering RC for: {}", info.branch_name);

        if self.dry_run {
            return Ok(());
        }

        ctx.github
            .workflow_run("release-rc.yml", &[("release", info.slug())])?;
        println!("RC workflow triggered!");

        Ok(())
    }

    /// Select a release branch for RC creation with status info
    fn select_release_for_rc(&self, ctx: &Context) -> Result<Option<String>> {
        use cliclack::spinner;

        let sp = spinner();
        sp.start("Fetching release branches...");

        let _ = ctx.git.fetch();

        let local_branches = ctx.git.branches("release/*")?;
        let remote_branches = ctx.git.remote_branches("release/*")?;

        let mut branches: HashSet<String> = HashSet::new();
        for branch in local_branches.into_iter().chain(remote_branches) {
            if !branch.ends_with("-rc") && !branch.ends_with("-prep") {
                branches.insert(branch);
            }
        }

        if branches.is_empty() {
            sp.stop("No release branches found");
            bail!("No release branches found. Create one with: release start <CRATE>");
        }

        let mut release_branches: Vec<String> = branches
            .into_iter()
            .filter(|b| ReleaseBranchInfo::parse(b).is_some())
            .collect();
        release_branches.sort();

        sp.stop(format!("Found {} release branches", release_branches.len()));

        // Build select options
        let mut selector = cliclack::select("Select a release to create RC");

        for branch in &release_branches {
            selector = selector.item(branch.clone(), branch, "");
        }

        let selected: String = selector.interact().into_diagnostic()?;
        Ok(Some(selected))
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

        let result = cmd.run_non_interactive(&ctx);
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

        let result = cmd.run_non_interactive(&ctx);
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

        let result = cmd.run_non_interactive(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_rc_cmd_parses_branch() {
        let cmd = RcCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_rc_cmd_normalizes_rc_suffix() {
        let branch = "release/apollo-errors@0.2.0-rc";
        let base_branch = branch.strip_suffix("-rc").unwrap_or(branch);
        assert_eq!(base_branch, "release/apollo-errors@0.2.0");

        let info = ReleaseBranchInfo::parse(base_branch).unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_rc_cmd_branch_without_suffix() {
        let branch = "release/apollo-errors@0.2.0";
        let base_branch = branch.strip_suffix("-rc").unwrap_or(branch);
        assert_eq!(base_branch, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_rc_dry_run_with_existing_tags() {
        let git = FakeGitOps::new()
            .with_remote_branches(vec!["release/apollo-errors@0.2.0"])
            .with_tags(vec!["apollo-errors@0.2.0-rc.1"]);
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = RcCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: true,
        };

        assert!(cmd.run_non_interactive(&ctx).is_ok());
    }
}
