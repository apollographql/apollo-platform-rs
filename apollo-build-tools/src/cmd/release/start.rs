//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the RC and final branches and open the PR.

use crate::core::services::Context;
use crate::core::{git, interactive};
use crate::release_plan::create_release_plan;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;
use semver::Version;
use std::path::Path;

/// Information parsed from a release branch name
#[derive(Debug, Clone)]
pub struct ReleaseBranchInfo {
    /// The full branch name (e.g., "release/apollo-errors@0.2.0")
    pub branch_name: String,
    /// Primary crate name (e.g., "apollo-errors")
    pub primary_crate: String,
    /// Target version (e.g., "0.2.0")
    pub version: Version,
}

impl ReleaseBranchInfo {
    /// Parse a release branch name into its components
    pub fn parse(branch_name: &str) -> Option<Self> {
        // Match release/{crate}@{version} (base release branch, no -rc or -final suffix)
        let re = Regex::new(r"^release/(.+)@(\d+\.\d+\.\d+)$").ok()?;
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
        let tags = git::list_tags(
            workspace_root,
            &format!("{}-v{}-rc.*", self.primary_crate, self.version),
        )?;

        let mut max_rc = 0u32;
        let rc_re = Regex::new(&format!(
            r"^{}-v{}-rc\.(\d+)$",
            regex::escape(&self.primary_crate),
            regex::escape(&self.version.to_string())
        ))
        .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        for tag in tags {
            if let Some(caps) = rc_re.captures(&tag)
                && let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok())
            {
                max_rc = max_rc.max(num);
            }
        }

        Ok(max_rc + 1)
    }
}

/// Start a release
///
/// This creates the main release branch and pushes it to origin.
/// CI will automatically create the RC and final branches and open the PR.
#[derive(Args)]
pub struct StartCmd {
    /// Primary crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Specific version to release (calculated from commits if not specified)
    #[arg(long)]
    pub version: Option<String>,

    /// Git ref to create the release from (default: main)
    #[arg(long, value_name = "REF", default_value = "main")]
    pub git_ref: String,

    /// Dry-run mode: create local branch but skip push
    #[arg(long)]
    pub dry_run: bool,
}

impl StartCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release start <CRATE>"),
            },
        };

        if self.dry_run {
            println!("{}", "[dry-run] Branch will not be pushed".yellow());
            println!();
        }

        // Fetch latest from origin to ensure we have up-to-date refs
        println!("Fetching latest from origin...");
        git::fetch_origin(workspace_root)?;

        // Load workspace from current state to determine version info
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
        if git::remote_branch_exists(workspace_root, &release_branch)? {
            bail!("Release branch '{}' already exists.", release_branch);
        }

        // Print the release plan
        plan.print();
        println!();

        // Parse release info for display
        let info = ReleaseBranchInfo::parse(&release_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", release_branch))?;

        // Resolve the ref to push - use origin/<ref> for branch names to ensure we push remote state
        // but don't prefix commit hashes (40 hex chars) or already-qualified refs
        let source_ref = if self.git_ref.starts_with("origin/")
            || self.git_ref.contains('/')
            || is_commit_hash(&self.git_ref)
        {
            self.git_ref.clone()
        } else {
            format!("origin/{}", self.git_ref)
        };

        // Push the ref directly to origin as the release branch (no local modifications)
        println!("{}", "Creating release branch:".bold());
        println!("  {} (from {})", release_branch.cyan(), source_ref.cyan());
        git::push_ref_as_branch(workspace_root, &source_ref, &release_branch, self.dry_run)?;

        println!();
        println!("{}", "Release branch created!".green().bold());
        println!();

        if self.dry_run {
            println!(
                "{}",
                "Run without --dry-run to push and trigger CI.".yellow()
            );
        } else {
            println!("CI will now automatically:");
            println!(
                "  1. Create {} (final branch)",
                info.final_branch_name().cyan()
            );
            println!("  2. Open a PR from final → release branch");
            println!();
            println!("Next steps:");
            println!("  1. Wait for CI to create the final branch and PR");
            println!(
                "  2. To create an RC, run: {} release rc {}",
                "apollo-build-tools".cyan(),
                release_branch.cyan()
            );
            println!(
                "  3. If fixes needed, cherry-pick onto {} and push",
                release_branch
            );
            println!(
                "  4. Optionally curate the changelog on {}",
                info.final_branch_name()
            );
            println!("  5. When ready, merge the final PR to trigger publish");
        }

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

/// Check if a string looks like a git commit hash (40 hex characters)
fn is_commit_hash(s: &str) -> bool {
    s.len() == 40 && s.chars().all(|c| c.is_ascii_hexdigit())
}
