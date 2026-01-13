//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the RC and final branches and open the PR.

use crate::PublishStrategy;
use crate::cmd::publish_external::publish_external_dependency;
use crate::release_plan::create_release_plan;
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
    /// Handle external git dependencies before release
    ///
    /// - If publish strategy is CratesIo: fail (git deps not allowed)
    /// - If publish strategy is Registry: auto-publish to private registry
    /// - If no strategy set: fail with guidance
    fn handle_external_deps(
        &self,
        ctx: &Context,
        plan: &crate::release_plan::ReleasePlan,
    ) -> Result<()> {
        let dep_names: Vec<_> = plan.external_deps.iter().map(|d| d.name.as_str()).collect();

        match ctx.publish.strategy {
            Some(PublishStrategy::CratesIo) => {
                bail!(
                    "Cannot release to crates.io with external git dependencies.\n\
                     The following crates have git dependencies that must be resolved:\n  {}\n\n\
                     Either:\n\
                     - Wait for upstream releases and update to registry versions\n\
                     - Switch to a private registry with CARGO_PUBLISH_STRATEGY=registry",
                    dep_names.join(", ")
                );
            }
            Some(PublishStrategy::Registry) => {
                let registry = ctx.publish.registry_name.as_ref().ok_or_else(|| {
                    miette::miette!("Registry strategy requires CARGO_REGISTRY_NAME to be set")
                })?;

                println!();
                println!(
                    "{}",
                    "Publishing external git dependencies to registry...".bold()
                );
                println!();

                for dep in &plan.external_deps {
                    publish_external_dependency(ctx, dep, registry, self.dry_run)?;
                }

                println!();
                println!(
                    "{}",
                    "External dependencies published successfully!"
                        .green()
                        .bold()
                );
                println!();
                println!(
                    "{}",
                    "Note: Update Cargo.toml to use registry versions before finalizing release."
                        .yellow()
                );
                println!();
            }
            None => {
                bail!(
                    "Release has external git dependencies but no publish strategy is configured.\n\
                     The following crates have git dependencies:\n  {}\n\n\
                     Set CARGO_PUBLISH_STRATEGY to 'registry' to auto-publish to a private registry,\n\
                     or 'crates-io' if you need to resolve these dependencies first.",
                    dep_names.join(", ")
                );
            }
        }

        Ok(())
    }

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

        // Load workspace from current state to determine version info
        let workspace = Workspace::load_with_context(ctx)?;
        let mut plan = create_release_plan(&workspace, &crate_name)?;

        // Override version if specified
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            plan.override_primary_version(version);
        }

        // Handle external git dependencies
        if !plan.external_deps.is_empty() {
            self.handle_external_deps(ctx, &plan)?;
        }

        // Check if release branch already exists
        let release_branch = plan.branch_name();
        if ctx.git.remote_branch_exists(&release_branch)? {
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
        ctx.git
            .push_ref_as_branch(&source_ref, &release_branch, self.dry_run)?;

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
