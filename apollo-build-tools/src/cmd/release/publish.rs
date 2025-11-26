//! Tag and publish a release
//!
//! This command is primarily used by CI to tag releases after the final PR is merged.

use crate::cmd::release::prepare::ReleaseBranchInfo;
use crate::core::git;
use crate::release_plan::create_release_plan;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{bail, Result};
use regex::Regex;
use std::path::Path;

/// Tag and publish a release
///
/// This command is primarily used by CI. After the final PR is merged,
/// CI calls this command to:
/// 1. Create git tags for all crates in the release
/// 2. The tags trigger crates.io publishing (if configured)
#[derive(Args)]
pub struct PublishCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    pub branch: String,

    /// Dry-run mode: create local tags but skip push
    #[arg(long)]
    pub dry_run: bool,
}

impl PublishCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        // Determine if this is an RC or final publish based on branch name
        if self.branch.ends_with("-rc") {
            self.publish_rc(workspace_root)
        } else if self.branch.ends_with("-final") {
            bail!(
                "Cannot publish from final branch directly.\n\
                 The final branch should be merged into the release branch first.\n\
                 Then run: release publish <release-branch>"
            );
        } else {
            self.publish_final(workspace_root)
        }
    }

    /// Publish an RC release
    fn publish_rc(&self, workspace_root: &Path) -> Result<()> {
        // Parse the RC branch name to get the base release info
        // release/apollo-errors-v0.2.0-rc -> release/apollo-errors-v0.2.0
        let base_branch = self.branch.strip_suffix("-rc")
            .ok_or_else(|| miette::miette!("Invalid RC branch name: {}", self.branch))?;

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(workspace_root)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the RC branch
        git::checkout_branch(workspace_root, &self.branch)?;

        // Load workspace and create release plan
        let workspace = Workspace::load(workspace_root)?;
        let plan = create_release_plan(&workspace, &info.primary_crate)?;

        // Get the current RC number from the Cargo.toml version on the RC branch
        let current_rc = self.get_current_rc_number(workspace_root, &workspace, &info)?;

        println!(
            "Publishing RC.{} for release '{}'...",
            current_rc,
            info.branch_name
        );
        println!();

        // Create and push RC tags
        println!("{}", "Creating tags:".bold());
        for release in &plan.releases {
            let rc_version = crate::version::make_rc_version(&release.new_version, current_rc);
            let tag = tag_name(&release.name, &rc_version);
            println!("  {}", tag.cyan());
            git::create_and_push_tag(workspace_root, &tag, self.dry_run)?;
        }

        println!();
        println!(
            "{}",
            format!("RC.{} published successfully!", current_rc)
                .green()
                .bold()
        );

        Ok(())
    }

    /// Publish a final release
    fn publish_final(&self, workspace_root: &Path) -> Result<()> {
        let info = ReleaseBranchInfo::parse(&self.branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", self.branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(workspace_root)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the release branch
        git::checkout_branch(workspace_root, &info.branch_name)?;

        // Load workspace and create release plan
        let workspace = Workspace::load(workspace_root)?;
        let plan = create_release_plan(&workspace, &info.primary_crate)?;

        println!(
            "Publishing final release for '{}'...",
            info.branch_name
        );
        println!();

        // Create and push final tags
        println!("{}", "Creating tags:".bold());
        for release in &plan.releases {
            let tag = tag_name(&release.name, &release.new_version);
            println!("  {}", tag.cyan());
            git::create_and_push_tag(workspace_root, &tag, self.dry_run)?;
        }

        println!();
        println!(
            "{}",
            format!("Release {} published successfully!", info.version)
                .green()
                .bold()
        );
        println!();
        println!("Next steps:");
        println!("  1. Merge {} to main (reconciliation)", info.branch_name);
        println!("  2. Delete release branches after reconciliation");

        Ok(())
    }

    /// Get the current RC number from the Cargo.toml version on the RC branch
    fn get_current_rc_number(
        &self,
        workspace_root: &Path,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<u32> {
        let crate_info = workspace.get_crate(&info.primary_crate)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", info.primary_crate))?;

        let cargo_toml_path = workspace_root.join(&crate_info.path).join("Cargo.toml");
        let content = std::fs::read_to_string(&cargo_toml_path)
            .map_err(|e| miette::miette!("Failed to read {}: {}", cargo_toml_path.display(), e))?;

        // Parse version from Cargo.toml
        let re = Regex::new(r#"version\s*=\s*"([^"]+)""#)
            .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        let version_str = re
            .captures(&content)
            .and_then(|caps| caps.get(1))
            .map(|m| m.as_str())
            .ok_or_else(|| miette::miette!("Could not find version in Cargo.toml"))?;

        // Extract RC number from version like "0.2.0-rc.1"
        let rc_re = Regex::new(r"-rc\.(\d+)$")
            .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        rc_re
            .captures(version_str)
            .and_then(|caps| caps.get(1))
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .ok_or_else(|| {
                miette::miette!(
                    "Version '{}' does not appear to be an RC version (expected -rc.N suffix)",
                    version_str
                )
            })
    }
}
