//! Create RC tags (CI only)
//!
//! This command creates and pushes RC tags after CI has passed.
//! It reads the RC version from the RC branch's Cargo.toml files.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan;
use crate::services::Context;
use crate::support::git;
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
pub(crate) struct RcTagCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl RcTagCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let info = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        let rc_branch = info.rc_branch_name();

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Ensure RC branch exists
        if !ctx.git.branch_exists(&rc_branch)? && !ctx.git.remote_branch_exists(&rc_branch)? {
            bail!(
                "RC branch '{}' does not exist. Run rc-create first.",
                rc_branch
            );
        }

        // Checkout the RC branch to read versions
        ctx.git.checkout(&rc_branch)?;

        // Load workspace from RC branch (has RC versions in Cargo.toml)
        let workspace = Workspace::load_from_metadata(ctx)?;

        // Get the crate list from the manifest if present; fall back to a
        // workspace scan for branches created before manifests were introduced.
        let crate_names: Vec<String> = if let Some(manifest) = ReleaseManifest::read(ctx)? {
            manifest.releases.into_iter().map(|e| e.name).collect()
        } else {
            let plan = create_release_plan(&workspace, &info.primary_crate)?;
            plan.releases.into_iter().map(|r| r.name).collect()
        };

        println!("Creating RC tags for: {}", info.branch_name.cyan());
        println!();

        if self.dry_run {
            println!("{}", "Tags that would be created:".bold());
            for name in &crate_names {
                // Read version from Cargo.toml (it's already the RC version)
                let crate_info = workspace.get_crate(name).unwrap();
                let tag = tag_name(name, &crate_info.version);
                println!("  {}", tag.cyan());
            }
            return Ok(());
        }

        // Create and push tags
        println!("{}", "Creating and pushing tags:".bold());
        for name in &crate_names {
            let crate_info = workspace.get_crate(name).unwrap();
            let tag = tag_name(name, &crate_info.version);
            println!("  {}", tag.cyan());
            git::create_and_push_tag(&*ctx.git, &tag, false)?;
        }

        println!();
        println!("{}", "RC tags created and pushed!".green().bold());

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::version::tag_name;

    fn test_context(git: FakeGitOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_rc_tag_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git);

        let cmd = RcTagCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Invalid release branch")
        );
    }

    #[test]
    fn test_rc_tag_branch_not_exists() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = RcTagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("does not exist"));
    }

    #[test]
    fn test_rc_tag_cmd_parses_branch() {
        let cmd = RcTagCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
    }

    #[test]
    fn test_rc_tag_cmd_normalizes_suffixes() {
        // Test -rc suffix normalization
        let branch = "release/apollo-errors@0.2.0-rc";
        let base = branch
            .strip_suffix("-rc")
            .or_else(|| branch.strip_suffix("-final"))
            .unwrap_or(branch);
        assert_eq!(base, "release/apollo-errors@0.2.0");
    }

    #[test]
    fn test_tag_name_format() {
        let version = semver::Version::parse("0.2.0-rc.1").unwrap();
        let tag = tag_name("apollo-errors", &version);

        assert_eq!(tag, "apollo-errors@0.2.0-rc.1");
    }

    #[test]
    fn test_tag_name_final_version() {
        let version = semver::Version::new(1, 0, 0);
        let tag = tag_name("my-crate", &version);

        assert_eq!(tag, "my-crate@1.0.0");
    }

    #[test]
    fn test_rc_branch_name_from_info() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let rc_branch = info.rc_branch_name();

        assert_eq!(rc_branch, "release/apollo-errors@0.2.0-rc");
    }
}
