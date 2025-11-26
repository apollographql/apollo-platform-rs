//! Prepare a release
//!
//! Creates the main release branch along with RC and final branches,
//! then opens a PR from final to release branch.

use crate::changelog_rollup::ChangelogRollup;
use crate::core::{git, github, interactive};
use crate::release_plan::create_release_plan;
use crate::version::{make_rc_version, update_cargo_toml_version};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{bail, Result};
use regex::Regex;
use semver::Version;
use std::path::Path;

/// Information parsed from a release branch name
#[derive(Debug, Clone)]
pub struct ReleaseBranchInfo {
    /// The full branch name (e.g., "release/apollo-errors-v0.2.0")
    pub branch_name: String,
    /// Primary crate name (e.g., "apollo-errors")
    pub primary_crate: String,
    /// Target version (e.g., "0.2.0")
    pub version: Version,
}

impl ReleaseBranchInfo {
    /// Parse a release branch name into its components
    pub fn parse(branch_name: &str) -> Option<Self> {
        // Match release/{crate}-v{version} (base release branch, no -rc or -final suffix)
        let re = Regex::new(r"^release/(.+)-v(\d+\.\d+\.\d+)$").ok()?;
        let caps = re.captures(branch_name)?;

        let primary_crate = caps.get(1)?.as_str().to_string();
        let version_str = caps.get(2)?.as_str();
        let version = Version::parse(version_str).ok()?;

        Some(Self {
            branch_name: branch_name.to_string(),
            primary_crate,
            version,
        })
    }

    /// Get the RC branch name (single ephemeral branch, reset on each push)
    pub fn rc_branch_name(&self) -> String {
        format!("{}-rc", self.branch_name)
    }

    /// Get the final branch name
    pub fn final_branch_name(&self) -> String {
        format!("{}-final", self.branch_name)
    }

    /// Find the next RC number by scanning existing RC tags
    pub fn next_rc_number(&self, workspace_root: &Path) -> Result<u32> {
        // Check for existing RC tags (not branches - RC branch is now single/ephemeral)
        let tags = git::list_tags(workspace_root, &format!("{}-v{}-rc.*", self.primary_crate, self.version))?;

        let mut max_rc = 0u32;
        let rc_re = Regex::new(&format!(
            r"^{}-v{}-rc\.(\d+)$",
            regex::escape(&self.primary_crate),
            regex::escape(&self.version.to_string())
        ))
        .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        for tag in tags {
            if let Some(caps) = rc_re.captures(&tag) {
                if let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()) {
                    max_rc = max_rc.max(num);
                }
            }
        }

        Ok(max_rc + 1)
    }
}

/// Prepare a release
///
/// This creates the main release branch along with RC and final branches,
/// then opens a PR from final to release branch.
#[derive(Args)]
pub struct PrepareCmd {
    /// Primary crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Specific version to release (calculated from commits if not specified)
    #[arg(long)]
    pub version: Option<String>,

    /// Dry-run mode: create local branches but skip push and PR creation
    #[arg(long)]
    pub dry_run: bool,
}

impl PrepareCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release prepare <CRATE>"),
            },
        };

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Local branches will be created, but no push or PR".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(workspace_root)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Load workspace and create release plan using the pinned dependency model
        let workspace = Workspace::load(workspace_root)?;
        let mut plan = create_release_plan(&workspace, &crate_name)?;

        // Override version if specified
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            plan.override_primary_version(version);
        }

        // Check if release branch already exists
        let release_branch = plan.branch_name();
        if git::branch_exists(workspace_root, &release_branch)? {
            bail!("Release branch '{}' already exists.", release_branch);
        }

        // Print the release plan
        plan.print();
        println!();

        // Store original branch to return to
        let original_branch = git::current_branch(workspace_root)?;

        // Parse release info for creating derivative branches
        let info = ReleaseBranchInfo::parse(&release_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", release_branch))?;

        // 1. Create the main release branch from current branch (usually main)
        println!("{}", "Creating release branches:".bold());
        println!("  {} (main release branch)", release_branch.cyan());
        git::create_branch(workspace_root, &release_branch)?;
        git::push_branch(workspace_root, self.dry_run)?;

        // Collect crate info for commit messages
        let crate_names: Vec<String> = plan.releases.iter().map(|r| r.name.clone()).collect();
        let crate_list = crate_names.join(", ");

        // 2. Create RC branch (single ephemeral branch)
        let rc_branch = info.rc_branch_name();
        println!("  {} (RC branch)", rc_branch.cyan());

        // Create RC branch from release branch
        git::create_branch(workspace_root, &rc_branch)?;

        // Update versions to -rc.1 (first RC)
        let rollup = ChangelogRollup::new(workspace_root);
        for release in &plan.releases {
            let rc_version = make_rc_version(&release.new_version, 1);
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");
            update_cargo_toml_version(&cargo_toml, &rc_version)?;

            // Roll up changelog
            let crate_path = workspace_root.join(&crate_info.path);
            rollup.rollup(&crate_path, &rc_version.to_string(), false)?;
        }

        // Commit and push RC branch
        let rc_msg = format!("release({}): v{}-rc.1", crate_list, info.version);
        git::add_all(workspace_root)?;
        git::commit(workspace_root, &rc_msg)?;
        git::push_branch(workspace_root, self.dry_run)?;

        // 3. Create final branch with release versions
        let final_branch = info.final_branch_name();
        println!("  {} (final release)", final_branch.cyan());

        // Switch back to release branch first, then create final branch
        git::checkout_branch(workspace_root, &release_branch)?;
        git::create_branch(workspace_root, &final_branch)?;

        // Update versions to final
        let rollup = ChangelogRollup::new(workspace_root);
        for release in &plan.releases {
            let crate_info = workspace.get_crate(&release.name).unwrap();
            let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");
            update_cargo_toml_version(&cargo_toml, &release.new_version)?;

            // Roll up changelog with final version
            let crate_path = workspace_root.join(&crate_info.path);
            rollup.rollup(&crate_path, &release.new_version.to_string(), false)?;
        }

        // Commit and push final branch
        let final_msg = format!("release({}): v{}", crate_list, info.version);
        git::add_all(workspace_root)?;
        git::commit(workspace_root, &final_msg)?;
        git::push_branch(workspace_root, self.dry_run)?;

        // 4. Create PR from final branch to release branch
        println!();
        println!("{}", "Creating final PR:".bold());

        let title = format!("release({}): v{}", info.primary_crate, info.version);
        let body = format!(
            "## Summary\n\
             Final release for {} v{}\n\n\
             This PR contains the final version bumps and curated changelog.\n\n\
             **Merge this PR to trigger the final release.**\n\n\
             When merged, CI will:\n\
             - Create git tags for all crates\n\
             - Create GitHub releases with changelogs\n\
             - Publish to crates.io (if configured)\n\
             - Open a reconciliation PR to main\n\n\
             ### Crates\n{}\n",
            info.primary_crate,
            info.version,
            crate_names
                .iter()
                .map(|c| format!("- {}", c))
                .collect::<Vec<_>>()
                .join("\n")
        );

        let pr_url = if self.dry_run {
            println!("  {} Would create PR: {} → {}", "[dry-run]".yellow(), final_branch, release_branch);
            None
        } else {
            let url = github::create_pr(
                workspace_root,
                &github::CreatePrOptions {
                    base: &release_branch,
                    title: &title,
                    body: &body,
                    draft: false,
                },
                false,
            )?;
            println!("  PR created: {}", url.cyan());
            Some(url)
        };

        // Switch back to release branch
        git::checkout_branch(workspace_root, &release_branch)?;

        // Return to original branch if different
        if original_branch != release_branch {
            git::checkout_branch(workspace_root, &original_branch)?;
        }

        println!();
        println!("{}", "Release prepared successfully!".green().bold());
        println!();
        println!("Branches created:");
        println!(
            "  {} - main release branch (push fixes here)",
            release_branch.cyan()
        );
        println!(
            "  {} - RC branch (reset by CI on each push)",
            rc_branch.cyan()
        );
        println!(
            "  {} - final version (curate changelog here)",
            final_branch.cyan()
        );

        if let Some(url) = pr_url {
            println!();
            println!("Final PR: {}", url.cyan());
        }

        println!();
        println!(
            "{}",
            "CI will automatically update RC and final branches when you push to the release branch."
                .dimmed()
        );
        println!();
        println!("Next steps:");
        println!("  1. Test the RC by depending on the {} branch", rc_branch);
        println!(
            "  2. If fixes needed, cherry-pick onto {} and push (CI updates branches)",
            release_branch
        );
        println!("  3. Optionally curate the changelog on {}", final_branch);
        println!("  4. When ready, merge the final PR to publish");

        // Print re-pin actions if any
        if !plan.repin_only.is_empty() {
            println!();
            println!(
                "{}",
                "Note: After publish, these crates will be re-pinned:".yellow()
            );
            for repin in &plan.repin_only {
                println!(
                    "  {} → {} pinned to {}",
                    repin.crate_name, repin.dependency, repin.new_tag
                );
            }
        }

        Ok(())
    }
}
