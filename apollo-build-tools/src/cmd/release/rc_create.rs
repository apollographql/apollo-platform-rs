//! Create RC branch (CI only)
//!
//! This command creates the RC branch from the release branch,
//! updates versions to -rc.N, and rolls up changelogs.
//! It does NOT create tags - that's done by `rc-tag` after CI passes.

use crate::changelog_rollup::ChangelogRollup;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::{cargo, git};
use crate::release_plan::create_release_plan;
use crate::version::{make_rc_version, update_cargo_toml_version, update_dependency_versions};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{bail, Result};
use semver::Version;
use std::collections::HashMap;
use std::path::Path;

/// Create RC branch with version updates (CI only)
///
/// This is called by CI after `release rc` triggers the workflow.
/// It creates the RC branch, updates versions, and pushes - but does NOT tag.
#[derive(Args)]
pub struct RcCreateCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RcCreateCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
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

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Ensure release branch exists
        if !git::branch_exists(workspace_root, &info.branch_name)?
            && !git::remote_branch_exists(workspace_root, &info.branch_name)?
        {
            bail!("Release branch '{}' does not exist.", info.branch_name);
        }

        // Checkout the release branch
        git::checkout_branch(workspace_root, &info.branch_name)?;

        // Load workspace and get release plan
        let workspace = Workspace::load(workspace_root)?;
        let plan = create_release_plan(&workspace, &info.primary_crate)?;
        let crate_names: Vec<String> = plan.releases.iter().map(|r| r.name.clone()).collect();
        let crate_list = crate_names.join(", ");

        // Create/recreate RC branch
        let rc_branch = info.rc_branch_name();
        let rc_number = info.next_rc_number(workspace_root)?;

        println!(
            "Creating RC.{} branch for: {}",
            rc_number,
            info.branch_name.cyan()
        );
        println!("  Crates: {}", crate_list);
        println!();

        // Delete existing RC branch if it exists
        if git::branch_exists(workspace_root, &rc_branch)? {
            println!("{}", "Deleting existing RC branch...".dimmed());
            if !self.dry_run {
                git::delete_branch(workspace_root, &rc_branch)?;
                let _ = git::delete_remote_branch(workspace_root, &rc_branch, false);
            }
        }

        if self.dry_run {
            println!(
                "  {} Would create branch: {}",
                "[dry-run]".yellow(),
                rc_branch
            );
            println!(
                "  {} Would bump versions to -rc.{}",
                "[dry-run]".yellow(),
                rc_number
            );
            return Ok(());
        }

        // Create new RC branch from release branch
        println!("{}", "Creating RC branch...".bold());
        git::create_branch(workspace_root, &rc_branch)?;

        // Build version map for all releasing crates
        let version_map: HashMap<String, Version> = plan
            .releases
            .iter()
            .map(|r| (r.name.clone(), make_rc_version(&r.new_version, rc_number)))
            .collect();

        // Update versions to -rc.N
        println!("{}", "Updating versions...".bold());
        let rollup = ChangelogRollup::new(workspace_root);
        for release in &plan.releases {
            let rc_version = make_rc_version(&release.new_version, rc_number);
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

            println!("  {} -> {}", release.name, rc_version);
            update_cargo_toml_version(&cargo_toml, &rc_version)?;

            // Update internal dependency versions to match RC versions
            update_dependency_versions(&cargo_toml, &version_map)?;

            // Roll up changelog
            let crate_path = workspace_root.join(&crate_info.path);
            rollup.rollup(&crate_path, &rc_version.to_string(), false)?;
        }

        // Update Cargo.lock only if releasing a binary crate
        let has_binary = plan.releases.iter().any(|r| {
            workspace
                .get_crate(&r.name)
                .map(|c| c.is_binary)
                .unwrap_or(false)
        });
        if has_binary {
            println!("{}", "Updating Cargo.lock...".dimmed());
            cargo::update_lockfile(workspace_root)?;
        }

        // Commit and push RC branch
        println!("{}", "Committing and pushing...".bold());
        let rc_msg = format!("release: {} v{}-rc.{}", crate_list, info.version, rc_number);
        git::add_all(workspace_root)?;
        git::commit(workspace_root, &rc_msg)?;
        git::force_push_branch(workspace_root, false)?;

        println!();
        println!(
            "{}",
            format!("RC.{} branch created and pushed!", rc_number)
                .green()
                .bold()
        );
        println!();
        println!("Branch: {}", rc_branch.cyan());
        println!();
        println!("CI will now run tests. Tags will be created after CI passes.");

        Ok(())
    }
}
