//! Publish crates to cargo registry
//!
//! This command publishes crates to a cargo registry after tags have been pushed.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan_from_git;
use crate::services::Context;
use crate::support::config::ReleaseConfig;
use crate::version::ResolvedPublish;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Publish crates to cargo registry
///
/// This command publishes crates to a cargo registry. It should be run after
/// `release publish --push` has successfully pushed the git tags.
///
/// Only applicable for `registry` or `crates-io` publish strategies.
#[derive(Args)]
pub(crate) struct CargoPublishCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl CargoPublishCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();

        // Load release configuration
        let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
        let publish = config.publish();

        // Check if publishing is configured
        let registry_name = match publish {
            ResolvedPublish::Registry { name } => name.clone(),
            ResolvedPublish::CratesIo => {
                bail!("crates-io publishing is not yet implemented. Use registry strategy.");
            }
        };

        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        // Parse release branch info
        let base_branch = branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(&branch);

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        // Load workspace
        let workspace = Workspace::load_with_context(ctx)?;

        // Find the release commit by looking for the version in the commit message
        let release_pattern = format!("v{}", info.version);
        let release_commit = ctx
            .git
            .find_commit_by_message(&release_pattern)?
            .ok_or_else(|| {
                miette::miette!(
                    "Release commit not found. Looking for commit containing '{}'",
                    release_pattern
                )
            })?;

        // Get the diff for the release commit
        let release_diff = ctx.git.diff_commit(&release_commit)?;

        // Create release plan from the git diff (extracts actual bumped crates)
        let plan = create_release_plan_from_git(&workspace, &info.primary_crate, &release_diff)?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Would publish the following crates:".yellow()
            );
        } else {
            println!("{}", "Publishing crates to registry:".bold());
        }

        for release in &plan.releases {
            println!("  {} v{}", release.name.cyan(), release.new_version);
            if !self.dry_run {
                ctx.cargo.publish(&release.name, &registry_name, false)?;
            }
        }

        println!();
        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
        } else {
            println!("{}", "Crates published successfully!".green().bold());
        }

        Ok(())
    }
}
