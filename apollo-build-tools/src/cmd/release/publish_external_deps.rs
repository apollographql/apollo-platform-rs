//! Publish external git dependencies to private registry
//!
//! This command is used by CI to publish external git dependencies before
//! updating the final branch. It reads the release plan and publishes any
//! external dependencies that haven't been published yet.

use crate::cmd::publish_external::publish_external_dependency;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan;
use crate::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Publish external git dependencies to private registry (CI only)
///
/// This command reads the release plan for a branch and publishes any external
/// git dependencies to the configured registry. External dependencies must be
/// published before the crates that depend on them can be published.
#[derive(Args)]
pub(crate) struct PublishExternalDepsCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    pub branch: String,

    /// Dry-run mode: show what would happen without publishing
    #[arg(long)]
    pub dry_run: bool,
}

impl PublishExternalDepsCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let info = ReleaseBranchInfo::parse(&self.branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", self.branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Load workspace and get release plan
        // This is called during an ongoing release where the branch already exists,
        // so we don't check primary_has_changes
        let workspace = Workspace::load_from_metadata(ctx)?;
        let mut plan = create_release_plan(&workspace, &info.primary_crate)?;
        plan.override_primary_version(info.version.clone());

        if plan.external_deps.is_empty() {
            println!("No external git dependencies to publish.");
            return Ok(());
        }

        let registry = match &ctx.publish.registry_name {
            Some(name) => name,
            None => {
                bail!("No registry configured. Set CARGO_REGISTRY_NAME environment variable.");
            }
        };

        println!("{}", "Publishing external git dependencies:".bold());
        println!();

        for dep in &plan.external_deps {
            publish_external_dependency(ctx, dep, registry, self.dry_run)?;
            println!();
        }

        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
        } else {
            println!(
                "{}",
                "External dependencies published successfully!"
                    .green()
                    .bold()
            );
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::CrateMeta;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_publish_external_deps_no_deps_is_noop() {
        // When the workspace has no external git deps, command exits early with Ok.
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("1.0.0"));
        let ctx = test_context(metadata);

        let cmd = PublishExternalDepsCmd {
            branch: "release/my-crate@1.0.0".to_string(),
            dry_run: false,
        };

        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_publish_external_deps_invalid_branch_errors() {
        let ctx = test_context(FakeMetadataOps::new());

        let cmd = PublishExternalDepsCmd {
            branch: "not-a-release-branch".to_string(),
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
    fn test_publish_external_deps_dry_run_no_deps_is_noop() {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("1.0.0"));
        let ctx = test_context(metadata);

        let cmd = PublishExternalDepsCmd {
            branch: "release/my-crate@1.0.0".to_string(),
            dry_run: true,
        };

        assert!(cmd.run(&ctx).is_ok());
    }
}
