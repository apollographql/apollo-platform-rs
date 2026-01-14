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
/// `release tag --push` has successfully pushed the git tags.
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

        // Get the diff between origin/main and the current branch
        // This shows all changes on the release branch, including version bumps
        // Use origin/main because in CI, only the release branch is checked out locally
        let release_diff = ctx.git.diff("origin/main")?;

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
