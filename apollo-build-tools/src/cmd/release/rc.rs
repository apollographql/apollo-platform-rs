//! Create and tag an RC release
//!
//! This command creates (or recreates) the RC branch from the release branch,
//! updates versions to -rc.N, rolls up changelogs, and tags the release.

use crate::changelog_rollup::ChangelogRollup;
use crate::cmd::release::prepare::ReleaseBranchInfo;
use crate::core::{cargo, git, interactive};
use crate::release_plan::create_release_plan;
use crate::version::{make_rc_version, tag_name, update_cargo_toml_version, update_dependency_versions};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{bail, Result};
use semver::Version;
use std::collections::HashMap;
use std::path::Path;

/// Create and tag an RC release
///
/// This command:
/// 1. Creates (or recreates) the RC branch from the release branch
/// 2. Updates Cargo.toml versions to -rc.N
/// 3. Rolls up changelogs
/// 4. Commits and pushes the RC branch
/// 5. Creates and pushes RC tags
#[derive(Args)]
pub struct RcCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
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

        // Normalize branch name - strip -rc suffix if present (we want the base release branch)
        let base_branch = branch
            .strip_suffix("-rc")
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

        // Check for uncommitted changes
        if git::has_uncommitted_changes(workspace_root)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Ensure release branch exists
        if !git::branch_exists(workspace_root, &info.branch_name)?
            && !git::remote_branch_exists(workspace_root, &info.branch_name)?
        {
            bail!(
                "Release branch '{}' does not exist.\n\
                 Run `release prepare` first to create it.",
                info.branch_name
            );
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
            "Creating RC.{} for: {}",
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
            println!();
            println!("{}", "Tags that would be created:".bold());
            for release in &plan.releases {
                let rc_version = make_rc_version(&release.new_version, rc_number);
                let tag = tag_name(&release.name, &rc_version);
                println!("  {}", tag.cyan());
            }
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

        // Create and push tags
        println!();
        println!("{}", "Creating tags:".bold());
        for release in &plan.releases {
            let rc_version = make_rc_version(&release.new_version, rc_number);
            let tag = tag_name(&release.name, &rc_version);
            println!("  {}", tag.cyan());
            git::create_and_push_tag(workspace_root, &tag, false)?;
        }

        // Return to release branch
        git::checkout_branch(workspace_root, &info.branch_name)?;

        println!();
        println!(
            "{}",
            format!("RC.{} created and tagged successfully!", rc_number)
                .green()
                .bold()
        );
        println!();
        println!("Next steps:");
        println!("  1. CI will run tests on the RC branch");
        println!("  2. Test by depending on the RC tags");
        println!("  3. If fixes needed, cherry-pick onto the release branch and run `release rc` again");
        println!("  4. When ready, merge the final PR to publish the release");

        Ok(())
    }
}
