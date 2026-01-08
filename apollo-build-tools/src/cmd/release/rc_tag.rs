//! Create RC tags (CI only)
//!
//! This command creates and pushes RC tags after CI has passed.
//! It reads the RC version from the RC branch's Cargo.toml files.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::services::Context;
use crate::core::git;
use crate::release_plan::create_release_plan;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Create and push RC tags (CI only)
///
/// This is called by CI after tests pass on the RC branch.
/// It creates tags based on the versions in the RC branch's Cargo.toml files.
#[derive(Args)]
pub struct RcTagCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RcTagCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => git::current_branch(workspace_root)?,
        };

        // Normalize branch name - strip -rc or -final suffix if present
        let base_branch = branch
            .strip_suffix("-rc")
            .or_else(|| branch.strip_suffix("-final"))
            .unwrap_or(&branch)
            .to_string();

        let info = ReleaseBranchInfo::parse(&base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        let rc_branch = info.rc_branch_name();

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Ensure RC branch exists
        if !git::branch_exists(workspace_root, &rc_branch)?
            && !git::remote_branch_exists(workspace_root, &rc_branch)?
        {
            bail!(
                "RC branch '{}' does not exist. Run rc-create first.",
                rc_branch
            );
        }

        // Checkout the RC branch to read versions
        git::checkout_branch(workspace_root, &rc_branch)?;

        // Load workspace from RC branch (has RC versions)
        let workspace = Workspace::load(workspace_root)?;
        let plan = create_release_plan(&workspace, &info.primary_crate)?;

        println!("Creating RC tags for: {}", info.branch_name.cyan());
        println!();

        if self.dry_run {
            println!("{}", "Tags that would be created:".bold());
            for release in &plan.releases {
                // Read version from Cargo.toml (it's already the RC version)
                let crate_info = workspace.get_crate(&release.name).unwrap();
                let tag = tag_name(&release.name, &crate_info.version);
                println!("  {}", tag.cyan());
            }
            return Ok(());
        }

        // Create and push tags
        println!("{}", "Creating and pushing tags:".bold());
        for release in &plan.releases {
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let tag = tag_name(&release.name, &crate_info.version);
            println!("  {}", tag.cyan());
            git::create_and_push_tag(workspace_root, &tag, false)?;
        }

        println!();
        println!("{}", "RC tags created and pushed!".green().bold());

        Ok(())
    }
}
