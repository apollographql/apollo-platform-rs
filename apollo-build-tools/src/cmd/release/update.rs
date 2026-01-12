//! Update final branch from release branch state
//!
//! This command is primarily used by CI. When someone pushes to a release branch,
//! CI calls this command to merge the release branch into the final branch
//! (preserving changelog curation).

use crate::changelog_rollup::ChangelogRollup;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::config::ReleaseConfig;
use crate::core::git;
use crate::core::services::Context;
use crate::release_plan::create_release_plan;
use crate::version::{convert_path_to_release_deps, repin_dependency, update_cargo_toml_version};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;
use std::collections::HashMap;
use std::process::Command;

/// Update final branch from current release branch state
///
/// This command is primarily used by CI. When someone pushes to a release branch,
/// CI calls this command to merge the release branch into the final branch
/// (preserving changelog curation).
#[derive(Args)]
pub struct UpdateCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    pub branch: String,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,

    /// Create or update the final PR after updating the branch
    #[arg(long)]
    pub create_pr: bool,
}

impl UpdateCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
        let info = ReleaseBranchInfo::parse(&self.branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", self.branch))?;

        // Check if release is already complete (tag exists)
        let release_tag = format!("{}@{}", info.primary_crate, info.version);
        if ctx.git.tag_exists(&release_tag)? {
            println!(
                "{}",
                format!(
                    "Release already complete: tag '{}' exists. Nothing to do.",
                    release_tag
                )
                .green()
            );
            return Ok(());
        }

        // Check if the final PR has been merged (release is being finalized)
        let final_branch = info.final_branch_name();
        if is_final_pr_merged(ctx, &final_branch)? {
            println!(
                "{}",
                "Final PR has been merged. Run 'release finish' to complete the release.".green()
            );
            return Ok(());
        }

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Check for uncommitted changes
        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        println!("Updating final branch for: {}", info.branch_name.cyan());
        println!();

        // Store the current branch to return to it later
        let original_branch = ctx.git.current_branch()?;

        // Ensure we're on the release branch
        ctx.git.checkout(&info.branch_name)?;

        // Load workspace and get release plan
        let workspace = Workspace::load_with_context(ctx)?;
        let mut plan = create_release_plan(&workspace, &info.primary_crate)?;
        // Use the version from the branch name (set by release start --version)
        plan.override_primary_version(info.version.clone());
        let crate_names: Vec<String> = plan.releases.iter().map(|r| r.name.clone()).collect();
        let crate_list = crate_names.join(", ");

        // Update final branch (merge to preserve changelog curation)
        self.update_final_branch(ctx, &info, &workspace, &plan, &crate_list)?;

        // Create or update the PR if requested
        if self.create_pr {
            self.create_or_update_pr(ctx, &info)?;
        }

        // Return to original branch
        if original_branch != info.branch_name {
            ctx.git.checkout(&original_branch)?;
        } else {
            ctx.git.checkout(&info.branch_name)?;
        }

        println!();
        println!("{}", "Final branch updated successfully!".green().bold());

        Ok(())
    }

    /// Create or update the final PR
    fn create_or_update_pr(&self, ctx: &Context, info: &ReleaseBranchInfo) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let final_branch = info.final_branch_name();

        println!();
        println!("{}", "Managing final PR:".bold());

        // Check if PR already exists
        if let Ok(pr_number) = ctx
            .github
            .pr_list(&info.branch_name, &final_branch)?
            .parse::<u32>()
        {
            println!(
                "  PR #{} already exists for {} → {}",
                pr_number.to_string().cyan(),
                final_branch,
                info.branch_name
            );
            println!("  {}", "✓".green());
            return Ok(());
        }

        if self.dry_run {
            println!(
                "  {} Would create PR: {} → {}",
                "[dry-run]".yellow(),
                final_branch,
                info.branch_name
            );
            return Ok(());
        }

        // Create the PR
        println!("  Creating PR: {} → {}", final_branch, info.branch_name);

        let pr_body = format!(
            r#"## Summary
Final release for {} v{}

This PR contains the final version bumps and curated changelog.

**After merging this PR, run `release finish` to trigger the publish workflow.**

The Release Publish workflow will:
- Create git tags for all crates
- Create GitHub releases with changelogs
- Publish to crates.io (if configured)"#,
            info.primary_crate, info.version
        );

        let pr_title = format!("release: {} v{}", info.primary_crate, info.version);

        let pr_url = ctx
            .github
            .pr_create(&info.branch_name, &final_branch, &pr_title, &pr_body)?;
        println!("  Created: {}", pr_url.cyan());

        // Push an empty commit to trigger CI on the new PR
        println!("  Triggering CI with empty commit...");
        ctx.git.checkout(&final_branch)?;
        git::ensure_git_user_configured(&*ctx.git)?;

        let commit_output = Command::new("git")
            .args(["commit", "--allow-empty", "-m", "chore: trigger CI"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !commit_output.status.success() {
            let stderr = String::from_utf8_lossy(&commit_output.stderr);
            println!("  {} Empty commit failed: {}", "⚠".yellow(), stderr);
        } else {
            ctx.git.push(self.dry_run)?;
        }

        println!("  {}", "✓".green());

        Ok(())
    }

    /// Update the final branch by merging the release branch into it
    fn update_final_branch(
        &self,
        ctx: &Context,
        info: &ReleaseBranchInfo,
        workspace: &Workspace,
        plan: &crate::release_plan::ReleasePlan,
        crate_list: &str,
    ) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        println!("{}", "Updating final branch (merge):".bold());

        let final_branch = info.final_branch_name();
        println!("  Branch: {}", final_branch.cyan());

        let local_exists = ctx.git.branch_exists(&final_branch)?;
        let remote_exists = ctx.git.remote_branch_exists(&final_branch)?;

        if !local_exists && !remote_exists {
            // Branch doesn't exist anywhere - create it fresh
            println!(
                "  {} Final branch does not exist, creating...",
                "!".yellow()
            );
            if self.dry_run {
                println!("  {} Would create final branch", "[dry-run]".yellow());
                return Ok(());
            }

            // Create final branch from release branch
            ctx.git.create_branch(&final_branch)?;

            // Load release configuration for dependency format
            let release_config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
            let resolved = release_config.publish().clone();

            // Build version map for all releasing crates (needed for dependency updates)
            let version_map: HashMap<String, Version> = plan
                .releases
                .iter()
                .map(|r| (r.name.clone(), r.new_version.clone()))
                .collect();

            // Update versions to final
            let rollup = ChangelogRollup::new(workspace_root, ctx.github_repo.as_deref());
            for release in &plan.releases {
                let crate_info = workspace.get_crate(&release.name).unwrap();
                let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");
                update_cargo_toml_version(&cargo_toml, &release.new_version, &*ctx.fs)?;

                // Convert path dependencies to release format (git+tag or crates.io)
                convert_path_to_release_deps(&cargo_toml, &version_map, &resolved, &*ctx.fs)?;

                // Roll up changelog
                let crate_path = workspace_root.join(&crate_info.path);
                rollup.rollup(
                    &crate_path,
                    &release.new_version.to_string(),
                    false,
                    &*ctx.fs,
                )?;
            }

            // Handle repin actions for dependents that aren't being released
            for repin in &plan.repin_only {
                if let Some(crate_info) = workspace.get_crate(&repin.crate_name)
                    && let Some(version) = version_map.get(&repin.dependency)
                {
                    let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");
                    repin_dependency(&cargo_toml, &repin.dependency, version, &resolved, &*ctx.fs)?;
                }
            }

            // Commit and push. Don't update Cargo.lock here - it will contain git SHAs
            // that become invalid after the final PR is squash-merged. The lockfile
            // is regenerated during `release publish` after the merge.
            let final_msg = format!("release: {} v{}", crate_list, info.version);
            ctx.git.add_all()?;
            ctx.git.commit(&final_msg)?;
            ctx.git.push(self.dry_run)?;
        } else {
            // Branch exists (locally and/or remotely) - merge into it
            if self.dry_run {
                println!(
                    "  {} Would merge {} into {}",
                    "[dry-run]".yellow(),
                    info.branch_name,
                    final_branch
                );
                return Ok(());
            }

            // Fetch and checkout final branch
            if !local_exists && remote_exists {
                // Branch only exists on remote - fetch it
                ctx.git.fetch_branch(&final_branch)?;
            }
            ctx.git.checkout(&final_branch)?;

            // Merge release branch into final (regular merge, not squash)
            let merge_msg = format!("merge: {} into {}", info.branch_name, final_branch);
            match ctx.git.merge(&info.branch_name, &merge_msg) {
                Ok(_) => {
                    // Load release configuration for dependency format
                    let release_config =
                        ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;
                    let resolved = release_config.publish().clone();

                    // Build version map for dependency conversion
                    let version_map: HashMap<String, Version> = plan
                        .releases
                        .iter()
                        .map(|r| (r.name.clone(), r.new_version.clone()))
                        .collect();

                    // After merge, smart-merge changesets into changelog and convert dependencies
                    let rollup = ChangelogRollup::new(workspace_root, ctx.github_repo.as_deref());
                    for release in &plan.releases {
                        let crate_info = workspace.get_crate(&release.name).unwrap();
                        let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

                        // Convert path dependencies to release format
                        convert_path_to_release_deps(
                            &cargo_toml,
                            &version_map,
                            &resolved,
                            &*ctx.fs,
                        )?;

                        // Smart-merge changesets to preserve manual edits
                        let crate_path = workspace_root.join(&crate_info.path);
                        rollup.smart_merge(
                            &crate_path,
                            &release.new_version.to_string(),
                            &*ctx.fs,
                        )?;
                    }

                    // Handle repin actions for dependents that aren't being released
                    for repin in &plan.repin_only {
                        if let Some(crate_info) = workspace.get_crate(&repin.crate_name)
                            && let Some(version) = version_map.get(&repin.dependency)
                        {
                            let cargo_toml =
                                workspace_root.join(&crate_info.path).join("Cargo.toml");
                            repin_dependency(
                                &cargo_toml,
                                &repin.dependency,
                                version,
                                &resolved,
                                &*ctx.fs,
                            )?;
                        }
                    }

                    // Commit and push. Don't update Cargo.lock here - it will contain git SHAs
                    // that become invalid after the final PR is squash-merged. The lockfile
                    // is regenerated during `release reconcile` after tags are pushed.
                    if git::has_uncommitted_changes(&*ctx.git)? {
                        ctx.git.add_all()?;
                        ctx.git.commit("chore: update dependencies after merge")?;
                    }

                    // Push final branch
                    ctx.git.push(self.dry_run)?;
                }
                Err(e) => {
                    // If merge fails (likely conflicts), report and continue
                    println!("  {} Merge failed: {}", "⚠".yellow(), e);
                    println!("  Manual intervention may be required.");
                    // Reset any partial merge state
                    let _ = std::process::Command::new("git")
                        .args(["merge", "--abort"])
                        .current_dir(workspace_root)
                        .output();
                    return Ok(());
                }
            }
        }

        println!("  {} Final branch updated", "✓".green());

        Ok(())
    }
}

/// Check if the final PR for this release has been merged
fn is_final_pr_merged(ctx: &Context, final_branch: &str) -> Result<bool> {
    match ctx.github.pr_list_by_head(final_branch, "merged")? {
        Some(_) => Ok(true),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(git: FakeGitOps, github: FakeGithubOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_update_invalid_branch_name() {
        let git = FakeGitOps::new();
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = UpdateCmd {
            branch: "not-a-release-branch".to_string(),
            dry_run: false,
            create_pr: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result
            .unwrap_err()
            .to_string()
            .contains("Invalid release branch"));
    }

    #[test]
    fn test_update_release_already_complete() {
        let git = FakeGitOps::new().with_tags(vec!["my-crate@1.0.0"]);
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = UpdateCmd {
            branch: "release/my-crate@1.0.0".to_string(),
            dry_run: false,
            create_pr: false,
        };

        // Should succeed early since tag exists
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    #[test]
    fn test_update_final_pr_already_merged() {
        use crate::core::services::PrState;

        let git = FakeGitOps::new();
        let github = FakeGithubOps::new().with_pr_state_for_head(
            "release/my-crate@1.0.0-final",
            PrState {
                number: 42,
                state: "closed".to_string(),
                merged_at: Some("2024-01-01T00:00:00Z".to_string()),
            },
        );
        let ctx = test_context(git, github);

        let cmd = UpdateCmd {
            branch: "release/my-crate@1.0.0".to_string(),
            dry_run: false,
            create_pr: false,
        };

        // Should succeed early since final PR is merged
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }
}
