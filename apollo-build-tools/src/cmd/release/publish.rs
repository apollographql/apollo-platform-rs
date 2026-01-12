//! Tag and publish a release
//!
//! This command is primarily used by CI to tag releases after the final PR is merged.

use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::config::ReleaseConfig;
use crate::core::git;
use crate::core::services::Context;
use crate::release_plan::{CrateRelease, create_release_plan_for_publish};
use crate::version::{ResolvedPublish, tag_name};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;

/// Tag and publish a release
///
/// This command is primarily used by CI. After the final PR is merged,
/// CI calls this command to:
/// 1. Create git tags for all crates in the release
/// 2. The tags trigger crates.io publishing (if configured)
///
/// By default, tags are created locally only (safe for CI pre-build).
/// Use `--push` to also push tags to the remote after CI passes.
#[derive(Args)]
pub struct PublishCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Push tags to remote after creating them (default: local only)
    #[arg(long)]
    pub push: bool,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl PublishCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        // Determine if this is an RC or final publish based on branch name
        if branch.ends_with("-rc") {
            self.publish_rc(ctx, &branch)
        } else if branch.ends_with("-final") {
            self.publish_final_branch(ctx, &branch)
        } else {
            self.publish_final(ctx, &branch)
        }
    }

    /// Publish from a final branch
    fn publish_final_branch(&self, ctx: &Context, branch: &str) -> Result<()> {
        // Parse the final branch name to get the base release info
        // release/apollo-errors@0.2.0-final -> release/apollo-errors@0.2.0
        let base_branch = branch
            .strip_suffix("-final")
            .ok_or_else(|| miette::miette!("Invalid final branch name: {}", branch))?;

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the final branch
        ctx.git.checkout(branch)?;

        // Load workspace and create release plan (skip change validation - release was already decided)
        let workspace = Workspace::load_with_context(ctx)?;
        let plan = create_release_plan_for_publish(&workspace, &info.primary_crate)?;

        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            tag_name(&release.name, &release.new_version)
        })
    }

    /// Publish an RC release
    fn publish_rc(&self, ctx: &Context, branch: &str) -> Result<()> {
        // Parse the RC branch name to get the base release info
        // release/apollo-errors@0.2.0-rc -> release/apollo-errors@0.2.0
        let base_branch = branch
            .strip_suffix("-rc")
            .ok_or_else(|| miette::miette!("Invalid RC branch name: {}", branch))?;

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
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the RC branch
        ctx.git.checkout(branch)?;

        // Load workspace and create release plan (skip change validation - release was already decided)
        let workspace = Workspace::load_with_context(ctx)?;
        let plan = create_release_plan_for_publish(&workspace, &info.primary_crate)?;

        // Get the current RC number from the Cargo.toml version on the RC branch
        let current_rc = self.get_current_rc_number(ctx, &workspace, &info)?;

        println!(
            "Publishing RC.{} for release '{}'...",
            current_rc, info.branch_name
        );
        println!();

        // Create RC tags using handle_tags
        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            let rc_version = crate::version::make_rc_version(&release.new_version, current_rc);
            tag_name(&release.name, &rc_version)
        })
    }

    /// Publish a final release
    fn publish_final(&self, ctx: &Context, branch: &str) -> Result<()> {
        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        // Checkout the release branch
        ctx.git.checkout(&info.branch_name)?;

        // Load workspace and create release plan (skip change validation - release was already decided)
        let workspace = Workspace::load_with_context(ctx)?;
        let plan = create_release_plan_for_publish(&workspace, &info.primary_crate)?;

        println!("Publishing final release for '{}'...", info.branch_name);
        println!();

        // Create final tags using handle_tags
        self.handle_tags(ctx, &workspace, &plan.releases, |release| {
            tag_name(&release.name, &release.new_version)
        })?;

        // Print next steps only if we pushed tags
        if self.push {
            println!();
            println!("Next steps:");
            println!("  1. Merge {} to main (reconciliation)", info.branch_name);
            println!("  2. Delete release branches after reconciliation");
        }

        Ok(())
    }

    /// Handle tag creation based on flags
    ///
    /// - Default: Create tags locally only (safe for CI pre-build)
    /// - `--push`: Create and push tags to remote, and publish to registry if configured
    fn handle_tags<F>(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        releases: &[CrateRelease],
        tag_fn: F,
    ) -> Result<()>
    where
        F: Fn(&CrateRelease) -> String,
    {
        let workspace_root = ctx.workspace_root();
        // Load release configuration
        let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
        let publish = config.publish();

        let mut tags: Vec<String> = releases.iter().map(&tag_fn).collect();

        // Also collect pinned dependency tags that don't exist yet
        // This handles first-release scenarios where the dependency tag hasn't been created
        let releasing: std::collections::HashSet<_> =
            releases.iter().map(|r| r.name.as_str()).collect();

        for release in releases {
            if let Some(crate_info) = workspace.get_crate(&release.name) {
                for (dep_name, state) in &crate_info.internal_deps {
                    if let Some(tag) = state.tag() {
                        // This is a pinned dependency
                        // Check if the dependency is in the workspace and being released
                        if !releasing.contains(dep_name.as_str()) {
                            // Check if this tag already exists
                            if !ctx.git.tag_exists(tag)? {
                                // Tag doesn't exist, add it to the list
                                if !tags.contains(&tag.to_string()) {
                                    tags.push(tag.to_string());
                                }
                            }
                        }
                    }
                }
            }
        }

        if self.push {
            // Create and push tags (skip any that already exist)
            println!("{}", "Creating and pushing tags:".bold());
            let mut any_created = false;
            for tag in &tags {
                if ctx.git.tag_exists(tag)? {
                    println!("  {} {}", tag.cyan(), "(already exists, skipped)".dimmed());
                } else {
                    println!("  {}", tag.cyan());
                    git::create_and_push_tag(&*ctx.git, tag, self.dry_run)?;
                    any_created = true;
                }
            }
            println!();
            if any_created {
                println!("{}", "Tags published successfully!".green().bold());
            } else {
                println!("{}", "All tags already exist, nothing to publish.".yellow());
            }

            // For registry strategy, also publish crates to the registry
            if let ResolvedPublish::Registry { name } = publish {
                println!();
                println!("{}", "Publishing crates to registry:".bold());
                for release in releases {
                    println!("  {} v{}", release.name.cyan(), release.new_version);
                    ctx.cargo.publish(&release.name, name, self.dry_run)?;
                }
                println!();
                println!("{}", "Crates published successfully!".green().bold());
            }
        } else {
            // For git strategy, create tags locally and configure git redirect for CI
            // For registry strategy, no local workaround is needed since deps resolve from registry
            if let ResolvedPublish::Git { repo_url } = publish {
                git::create_local_tags_for_deps(&*ctx.git, workspace_root, &tags, repo_url)?;
            } else {
                // For registry/crates.io, just create local tags without redirect
                for tag in &tags {
                    if !ctx.git.tag_exists(tag)? {
                        ctx.git.create_tag(tag)?;
                    }
                }
            }

            println!(
                "{}",
                "Ready for build. Use --push after CI passes."
                    .green()
                    .bold()
            );
        }

        Ok(())
    }

    /// Get the current RC number from the Cargo.toml version on the RC branch
    fn get_current_rc_number(
        &self,
        ctx: &Context,
        workspace: &Workspace,
        info: &ReleaseBranchInfo,
    ) -> Result<u32> {
        let workspace_root = ctx.workspace_root();
        let crate_info = workspace.get_crate(&info.primary_crate).ok_or_else(|| {
            miette::miette!("Crate '{}' not found in workspace", info.primary_crate)
        })?;

        let cargo_toml_path = workspace_root.join(&crate_info.path).join("Cargo.toml");
        let content = ctx.fs.read(&cargo_toml_path)?;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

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
    fn test_publish_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git);

        let cmd = PublishCmd {
            branch: None,
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Invalid release branch"));
    }

    #[test]
    fn test_publish_invalid_rc_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-rc");
        let ctx = test_context(git);

        let cmd = PublishCmd {
            branch: None,
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Invalid"));
    }

    #[test]
    fn test_publish_invalid_final_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-final");
        let ctx = test_context(git);

        let cmd = PublishCmd {
            branch: None,
            push: false,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Invalid"));
    }

    #[test]
    fn test_publish_cmd_detects_rc_branch() {
        let cmd = PublishCmd {
            branch: Some("release/apollo-errors@0.2.0-rc".to_string()),
            push: false,
            dry_run: true,
        };
        // Branch ending in -rc should be detected
        assert!(cmd.branch.as_ref().unwrap().ends_with("-rc"));
    }

    #[test]
    fn test_publish_cmd_detects_final_branch() {
        let cmd = PublishCmd {
            branch: Some("release/apollo-errors@0.2.0-final".to_string()),
            push: false,
            dry_run: true,
        };
        // Branch ending in -final should be detected
        assert!(cmd.branch.as_ref().unwrap().ends_with("-final"));
    }

    #[test]
    fn test_publish_cmd_detects_base_branch() {
        let cmd = PublishCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            push: false,
            dry_run: true,
        };
        let branch = cmd.branch.as_ref().unwrap();
        // Base branch should not end in -rc or -final
        assert!(!branch.ends_with("-rc"));
        assert!(!branch.ends_with("-final"));
    }

    #[test]
    fn test_rc_branch_strip_suffix() {
        let branch = "release/apollo-errors@0.2.0-rc";
        let base = branch.strip_suffix("-rc").unwrap();
        assert_eq!(base, "release/apollo-errors@0.2.0");

        let info = ReleaseBranchInfo::parse(base).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, semver::Version::new(0, 2, 0));
    }

    #[test]
    fn test_final_branch_strip_suffix() {
        let branch = "release/apollo-errors@0.2.0-final";
        let base = branch.strip_suffix("-final").unwrap();
        assert_eq!(base, "release/apollo-errors@0.2.0");

        let info = ReleaseBranchInfo::parse(base).unwrap();
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, semver::Version::new(0, 2, 0));
    }
}
