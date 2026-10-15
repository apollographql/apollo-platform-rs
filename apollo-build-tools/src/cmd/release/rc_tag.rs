//! Create RC tags (CI only)
//!
//! This command creates and pushes RC tags after CI has passed.
//! It tags the commit `ci rc-build` produced and reads the RC versions from it.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::git;
use crate::support::self_dependency::validate_no_self_dependencies;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::Result;

/// Create and push RC tags (CI only)
///
/// This is called by CI after tests pass on the RC commit.
/// It tags that commit with the versions in its Cargo.toml files.
#[derive(Args)]
pub(crate) struct RcTagCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Commit to tag: the `rc_sha` reported by `ci rc-build`, which CI has tested
    #[arg(long, value_name = "SHA")]
    pub commit: String,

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

        let base_info = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Check out the tested commit rather than the RC branch, which may have moved since
        ctx.git.checkout(&self.commit)?;

        // Stop before tagging a commit that cannot publish because a crate depends on itself
        validate_no_self_dependencies(&*ctx.metadata)?;

        // Load workspace from RC branch (has RC versions in Cargo.toml)
        let workspace = Workspace::load_from_metadata(ctx)?;

        let manifest = ReleaseManifest::read(ctx)?.ok_or_else(|| {
            miette::miette!(
                "No .release.json found on branch '{}'",
                base_info.branch_name
            )
        })?;
        let crate_names: Vec<String> = manifest.releases.into_iter().map(|e| e.name).collect();

        println!(
            "Creating RC tags for: {} at {}",
            base_info.branch_name.cyan(),
            self.commit.cyan()
        );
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
    use crate::services::CrateMeta;
    use crate::services::GitOps;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::version::tag_name;

    const FAKE_SHA: &str = "0123456789abcdef0123456789abcdef01234567";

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
            commit: FAKE_SHA.to_string(),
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
    fn test_rc_tag_commit_not_exists() {
        let git = FakeGitOps::new().with_current_branch("main");
        let ctx = test_context(git);

        let cmd = RcTagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            commit: FAKE_SHA.to_string(),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("does not exist"));
    }

    #[test]
    fn test_rc_tag_pushes_no_tag_when_a_crate_depends_on_itself() {
        let rc_branch = "release/my-crate@1.0.0-rc";
        let git = FakeGitOps::new()
            .with_current_branch(rc_branch)
            .with_branches([rc_branch]);
        git.commit("release: my-crate v1.0.0-rc.1").unwrap();
        let rc_sha = git.head_sha().unwrap();
        let git_ref = git.clone();
        let metadata = FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate")
                .with_version("1.0.0-rc.1")
                .with_self_dependency("dev-dependencies"),
        );
        let fs = FakeFileOps::with_files([(
            "/test/workspace/.release.json",
            r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#,
        )]);
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        );

        let err = RcTagCmd {
            branch: Some(rc_branch.to_string()),
            commit: rc_sha,
            dry_run: false,
        }
        .run(&ctx)
        .unwrap_err()
        .to_string();
        assert!(err.contains("my-crate lists itself"), "got: {err}");
        assert!(git_ref.pushed_tags().is_empty());
    }

    #[test]
    fn test_rc_tag_cmd_parses_branch() {
        let cmd = RcTagCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            commit: FAKE_SHA.to_string(),
            dry_run: false,
        };

        let info = ReleaseBranchInfo::parse(cmd.branch.as_ref().unwrap()).unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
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
