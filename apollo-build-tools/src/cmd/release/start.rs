//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the RC and final branches and open the PR.

use crate::release_plan::{create_release_plan, create_release_plan_with_additions};
use crate::services::{Context, GitOps};
use crate::support::interactive;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;
use semver::Version;

/// Information parsed from a release branch name
#[derive(Debug, Clone)]
pub(crate) struct ReleaseBranchInfo {
    /// The full branch name (e.g., "release/apollo-errors@0.2.0")
    pub branch_name: String,
    /// Primary crate name (e.g., "apollo-errors")
    pub primary_crate: String,
    /// Target version (e.g., "0.2.0")
    pub version: Version,
}

impl ReleaseBranchInfo {
    /// Parse a release branch name into its components
    pub(crate) fn parse(branch_name: &str) -> Option<Self> {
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
    pub(crate) fn rc_branch_name(&self) -> String {
        format!("{}-rc", self.branch_name)
    }

    /// Get the final branch name
    pub(crate) fn final_branch_name(&self) -> String {
        format!("{}-final", self.branch_name)
    }

    /// Find the next RC number by scanning existing RC tags
    pub(crate) fn next_rc_number(&self, git: &dyn GitOps) -> Result<u32> {
        // Check for existing RC tags (not branches - RC branch is now single/ephemeral)
        let pattern = format!("{}-v{}-rc.*", self.primary_crate, self.version);
        let tags = git.tags(&pattern)?;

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
pub(crate) struct StartCmd {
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
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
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
        ctx.git.fetch()?;

        // Load workspace
        let workspace = Workspace::load_with_context(ctx)?;

        // Check for related crates (e.g., derive macros) with changes
        let related = interactive::find_related_crates_with_changes(&workspace, &crate_name);
        let additional = interactive::prompt_include_related_crates(&related)?;

        // Create release plan with any additional crates the user confirmed
        let plan = if additional.is_empty() {
            create_release_plan(&workspace, &crate_name)?
        } else {
            create_release_plan_with_additions(&workspace, &crate_name, &additional)?
        };

        // Validate that the crate has changes
        if !plan.primary_has_changes {
            bail!(
                "Crate '{}' has no changes since last release ({})",
                crate_name,
                plan.primary_last_tag.as_ref().unwrap()
            );
        }

        let mut plan = plan;

        // Override version if specified
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            plan.override_primary_version(version);
        }

        // Print the release plan
        plan.print();
        println!();

        // Prompt for version changes (only if not already specified via CLI)
        if self.version.is_none() {
            let overrides = interactive::prompt_release_versions(&plan.release_versions())?;
            if !overrides.is_empty() {
                for ovr in overrides {
                    plan.override_crate_version(&ovr.crate_name, ovr.new_version);
                }
                // Show updated plan
                println!();
                plan.print();
                println!();
            }
        }

        // Check if release branch already exists (after potential version changes)
        let release_branch = plan.branch_name();
        if ctx.git.remote_branch_exists(&release_branch)? {
            bail!("Release branch '{}' already exists.", release_branch);
        }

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

        // Confirm before pushing (skip if dry-run since no changes will be made)
        if !self.dry_run && !interactive::confirm("Proceed with release?")? {
            println!("{}", "Release cancelled.".yellow());
            return Ok(());
        }

        // Push the ref directly to origin as the release branch (no local modifications)
        println!("{}", "Creating release branch:".bold());
        println!("  {} (from {})", release_branch.cyan(), source_ref.cyan());
        ctx.git
            .push_ref_as_branch(&source_ref, &release_branch, self.dry_run)?;

        println!();
        println!("{}", "Release branch created!".green().bold());
        println!();

        // If there are additional crates, trigger the workflow with full releases list
        // Otherwise, the push trigger will handle it (with just the primary crate)
        if !additional.is_empty() && !self.dry_run {
            // Build releases list with crate@version pairs
            let releases_list: Vec<String> = plan
                .releases
                .iter()
                .map(|r| format!("{}@{}", r.name, r.new_version))
                .collect();
            let releases_str = releases_list.join(",");

            println!("{}", "Triggering CI with releases:".bold());
            println!("  {}", releases_str.cyan());

            let status = std::process::Command::new("gh")
                .args([
                    "workflow",
                    "run",
                    "release-branch-update.yml",
                    "-f",
                    &format!("releases={}", releases_str),
                ])
                .status();

            match status {
                Ok(s) if s.success() => {
                    println!("  {}", "✓ Workflow triggered".green());
                }
                Ok(_) => {
                    println!(
                        "  {} Failed to trigger workflow. You may need to trigger it manually.",
                        "⚠".yellow()
                    );
                }
                Err(e) => {
                    println!(
                        "  {} Could not run gh command: {}. You may need to trigger the workflow manually.",
                        "⚠".yellow(),
                        e
                    );
                }
            }
            println!();
        }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::FakeGitOps;

    #[test]
    fn test_release_branch_info_parse_valid() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, Version::new(0, 2, 0));
    }

    #[test]
    fn test_release_branch_info_parse_with_dashes() {
        let info = ReleaseBranchInfo::parse("release/my-cool-crate@1.0.0").unwrap();
        assert_eq!(info.primary_crate, "my-cool-crate");
    }

    #[test]
    fn test_release_branch_info_parse_invalid_no_version() {
        assert!(ReleaseBranchInfo::parse("release/apollo-errors").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_rc_suffix() {
        // RC branches shouldn't match the base pattern
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@0.2.0-rc").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_final_suffix() {
        // Final branches shouldn't match the base pattern
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@0.2.0-final").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_prefix() {
        assert!(ReleaseBranchInfo::parse("feature/apollo-errors@0.2.0").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_version() {
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@invalid").is_none());
    }

    #[test]
    fn test_rc_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(info.rc_branch_name(), "release/apollo-errors@0.2.0-rc");
    }

    #[test]
    fn test_final_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(
            info.final_branch_name(),
            "release/apollo-errors@0.2.0-final"
        );
    }

    #[test]
    fn test_next_rc_number_no_existing_tags() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new();

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 1);
    }

    #[test]
    fn test_next_rc_number_with_existing_tags() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors-v0.2.0-rc.1".to_string(),
            "apollo-errors-v0.2.0-rc.2".to_string(),
            "apollo-errors-v0.2.0-rc.3".to_string(),
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 4);
    }

    #[test]
    fn test_next_rc_number_ignores_other_crate_tags() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors-v0.2.0-rc.1".to_string(),
            "other-crate-v0.2.0-rc.5".to_string(), // Different crate
            "apollo-errors-v0.3.0-rc.10".to_string(), // Different version
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 2);
    }

    #[test]
    fn test_is_commit_hash_valid() {
        assert!(is_commit_hash("a1b2c3d4e5f6789012345678901234567890abcd"));
    }

    #[test]
    fn test_is_commit_hash_uppercase() {
        assert!(is_commit_hash("A1B2C3D4E5F6789012345678901234567890ABCD"));
    }

    #[test]
    fn test_is_commit_hash_too_short() {
        assert!(!is_commit_hash("abc123"));
    }

    #[test]
    fn test_is_commit_hash_too_long() {
        assert!(!is_commit_hash("a1b2c3d4e5f6789012345678901234567890abcde"));
    }

    #[test]
    fn test_is_commit_hash_invalid_chars() {
        assert!(!is_commit_hash("g1b2c3d4e5f6789012345678901234567890abcd"));
    }

    #[test]
    fn test_is_commit_hash_not_a_hash() {
        assert!(!is_commit_hash("main"));
        assert!(!is_commit_hash("origin/main"));
    }
}
