//! Tag an RC release
//!
//! This command tags the RC branch, which triggers CI to perform any
//! additional release steps (e.g., publishing to crates.io).

use crate::cmd::release::prepare::ReleaseBranchInfo;
use crate::core::{git, interactive};
use crate::release_plan::create_release_plan;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{bail, Result};
use regex::Regex;
use std::path::Path;

/// Tag an RC release
///
/// This command tags the current state of the RC branch.
/// CI will then perform any additional release steps (e.g., publishing to crates.io).
#[derive(Args)]
pub struct RcCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    /// The -rc suffix will be added automatically if not present.
    pub branch: Option<String>,

    /// Dry-run mode: create local tags but skip push
    #[arg(long)]
    pub dry_run: bool,
}

impl RcCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        // Get branch name, either from argument or interactive selection
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => match interactive::select_release_branch(workspace_root)? {
                Some(b) => b,
                None => bail!("No branch specified. Usage: release rc <BRANCH>"),
            },
        };

        // Normalize branch name - add -rc suffix if not present
        let rc_branch = if branch.ends_with("-rc") {
            branch.clone()
        } else {
            format!("{}-rc", branch)
        };

        // Parse the RC branch name to get the base release info
        // release/apollo-errors-v0.2.0-rc -> release/apollo-errors-v0.2.0
        let base_branch = rc_branch
            .strip_suffix("-rc")
            .ok_or_else(|| miette::miette!("Invalid RC branch name: {}", rc_branch))?;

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

        // Fetch and checkout the RC branch
        let local_exists = git::branch_exists(workspace_root, &rc_branch)?;
        let remote_exists = git::remote_branch_exists(workspace_root, &rc_branch)?;

        if !local_exists && !remote_exists {
            bail!(
                "RC branch '{}' does not exist.\n\
                 Make sure the release has been prepared and CI has created the RC branch.",
                rc_branch
            );
        }

        if !local_exists && remote_exists {
            git::fetch_branch(workspace_root, &rc_branch)?;
        }
        git::checkout_branch(workspace_root, &rc_branch)?;

        // Load workspace and create release plan
        let workspace = Workspace::load(workspace_root)?;
        let plan = create_release_plan(&workspace, &info.primary_crate)?;

        // Get the current RC number from the Cargo.toml version on the RC branch
        let current_rc = self.get_current_rc_number(workspace_root, &workspace, &info)?;

        println!(
            "Tagging RC.{} for release '{}'...",
            current_rc,
            info.branch_name.cyan()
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
        if self.dry_run {
            println!(
                "{}",
                "Run without --dry-run to push tags and trigger CI.".yellow()
            );
        } else {
            println!(
                "{}",
                format!("RC.{} tagged successfully!", current_rc)
                    .green()
                    .bold()
            );
            println!();
            println!("CI will now:");
            println!("  1. Create GitHub releases for the RC tags");
            println!("  2. Publish to crates.io (if configured)");
        }

        Ok(())
    }

    /// Get the current RC number from the Cargo.toml version on the RC branch
    fn get_current_rc_number(
        &self,
        workspace_root: &Path,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<u32> {
        let crate_info = workspace.get_crate(&info.primary_crate).ok_or_else(|| {
            miette::miette!("Crate '{}' not found in workspace", info.primary_crate)
        })?;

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
        let rc_re =
            Regex::new(r"-rc\.(\d+)$").map_err(|e| miette::miette!("Invalid regex: {}", e))?;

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
