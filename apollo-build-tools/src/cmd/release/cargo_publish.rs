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

        // Load workspace and create release plan by comparing versions against main
        let workspace = Workspace::load_with_context(ctx)?;
        let plan = create_release_plan_from_git(
            &workspace,
            &info.primary_crate,
            &*ctx.git,
            "origin/main",
        )?;

        // Log the release plan details
        println!("{}", "Release Plan:".bold());
        println!("  Primary crate: {}", info.primary_crate.cyan());
        println!("  Crates to publish: {}", plan.releases.len());
        println!();

        // Show publish order with dependency information
        println!("{}", "Publish order (dependencies first):".bold());
        let release_set: std::collections::HashSet<_> =
            plan.releases.iter().map(|r| r.name.as_str()).collect();

        for (i, release) in plan.releases.iter().enumerate() {
            let crate_info = workspace.get_crate(&release.name);
            let deps_in_release: Vec<_> = crate_info
                .map(|info| {
                    info.internal_deps
                        .keys()
                        .filter(|dep| release_set.contains(dep.as_str()))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();

            if deps_in_release.is_empty() {
                println!(
                    "  {}. {} v{} (no deps in release)",
                    i + 1,
                    release.name.cyan(),
                    release.new_version
                );
            } else {
                println!(
                    "  {}. {} v{} (depends on: {})",
                    i + 1,
                    release.name.cyan(),
                    release.new_version,
                    deps_in_release.join(", ").dimmed()
                );
            }
        }
        println!();

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Would publish the following crates:".yellow()
            );
            for release in &plan.releases {
                println!("  {} v{}", release.name.cyan(), release.new_version);
            }
        } else {
            println!("{}", "Publishing crates to registry:".bold());
            for release in &plan.releases {
                println!(
                    "  Publishing {} v{}...",
                    release.name.cyan(),
                    release.new_version
                );
                ctx.cargo.publish(&release.name, &registry_name, false)?;
                println!("    {}", "Done".green());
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
