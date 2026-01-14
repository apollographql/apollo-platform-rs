//! Create GitHub releases for tagged crates
//!
//! This command creates GitHub releases for all crates that were tagged
//! as part of a release. It extracts the changelog section for each crate
//! and uses it as the release notes.
//!
//! Proc macros are excluded from GitHub releases - they are implementation
//! details of their parent crate and don't need separate releases.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan_from_git;
use crate::services::Context;
use crate::version::tag_name;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Create GitHub releases for all tagged crates (CI only)
///
/// This command is called by CI after tags have been pushed.
/// It creates a GitHub release for each tag with the changelog as release notes.
#[derive(Args)]
pub(crate) struct GithubReleaseCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without creating releases
    #[arg(long)]
    pub dry_run: bool,
}

impl GithubReleaseCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => {
                let branch = ctx.git.current_branch()?;
                if branch.is_empty() || branch == "HEAD" {
                    bail!("Not on a branch (detached HEAD). Please specify a branch name.");
                }
                branch
            }
        };

        // Parse branch name, handling -final suffix
        let base_branch = branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(&branch);

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no releases will be created".yellow()
            );
            println!();
        }

        println!("Creating GitHub releases for: {}", info.branch_name.cyan());
        println!();

        // Load workspace and create release plan from git diff to get all crates being released
        // Use origin/main because in CI, only the release branch is checked out locally
        let workspace = Workspace::load_from_metadata(ctx)?;
        let release_diff = ctx.git.diff("origin/main")?;
        let plan = create_release_plan_from_git(&workspace, &info.primary_crate, &release_diff)?;

        // Filter out proc macros - they don't get separate GitHub releases
        let releases_for_github: Vec<_> = plan
            .releases
            .iter()
            .filter(|release| {
                workspace
                    .get_crate(&release.name)
                    .is_some_and(|c| !c.is_proc_macro)
            })
            .collect();

        if releases_for_github.is_empty() {
            bail!("No crates to release (all are proc macros)");
        }

        println!("{}", "Crates to release:".bold());
        for release in &releases_for_github {
            let tag = tag_name(&release.name, &release.new_version);
            println!("  {} ({})", release.name.cyan(), tag.dimmed());
        }
        println!();

        println!("{}", "Creating releases:".bold());
        for release in &releases_for_github {
            let tag = tag_name(&release.name, &release.new_version);
            let version_str = release.new_version.to_string();

            // Get changelog for this crate/version
            let changelog = self.get_changelog(ctx, &release.name, &version_str);

            let release_notes = if changelog.is_empty() {
                format!("Release {} v{}", release.name, version_str)
            } else {
                changelog
            };

            if self.dry_run {
                println!(
                    "  {} Would create release for {}",
                    "[dry-run]".yellow(),
                    tag.cyan()
                );
                continue;
            }

            print!("  {}... ", tag.cyan());

            let title = format!("{} v{}", release.name, version_str);
            match ctx.github.release_create(&tag, &title, &release_notes) {
                Ok(()) => println!("{}", "created".green()),
                Err(e) => println!("{} ({})", "skipped".yellow(), e),
            }
        }

        println!();
        if self.dry_run {
            println!(
                "{}",
                "No changes made. Run without --dry-run to create releases.".yellow()
            );
        } else {
            println!("{}", "GitHub releases created!".green().bold());
        }

        Ok(())
    }

    /// Get the changelog section for a crate/version
    fn get_changelog(&self, ctx: &Context, crate_name: &str, version: &str) -> String {
        let workspace_root = ctx.workspace_root();
        // Load workspace to find crate path
        let workspace = match Workspace::load(workspace_root, &*ctx.fs) {
            Ok(ws) => ws,
            Err(_) => return String::new(),
        };

        let crate_info = match workspace.get_crate(crate_name) {
            Some(info) => info,
            None => return String::new(),
        };

        let changelog_path = workspace_root.join(&crate_info.path).join("CHANGELOG.md");
        if !ctx.fs.exists(&changelog_path) {
            return String::new();
        }

        let content = match ctx.fs.read(&changelog_path) {
            Ok(c) => c,
            Err(_) => return String::new(),
        };

        extract_version_section(&content, version).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::CrateMeta;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::workspace::fixtures::{CrateBuilder, feat};

    fn test_context_with_workspace(
        git: FakeGitOps,
        github: FakeGithubOps,
        workspace: &crate::workspace::Workspace,
    ) -> Context {
        // Create fake metadata that returns the workspace crates
        let mut metadata = FakeMetadataOps::new();
        for (name, crate_info) in &workspace.crates {
            metadata = metadata.with_crate(CrateMeta {
                name: name.clone(),
                version: crate_info.version.to_string(),
                path: crate_info.path.clone(),
                is_binary: crate_info.is_binary,
                is_proc_macro: crate_info.is_proc_macro,
                internal_deps: Vec::new(),
            });
        }

        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        )
    }

    /// Create a fake diff showing a version bump for a crate
    fn version_bump_diff(crate_name: &str, old_version: &str, new_version: &str) -> String {
        // CrateBuilder uses path format "crates/{name}"
        format!(
            r#"diff --git a/crates/{crate_name}/Cargo.toml b/crates/{crate_name}/Cargo.toml
--- a/crates/{crate_name}/Cargo.toml
+++ b/crates/{crate_name}/Cargo.toml
@@ -1,5 +1,5 @@
 [package]
 name = "{crate_name}"
-version = "{old_version}"
+version = "{new_version}"
 edition = "2024"
"#
        )
    }

    #[test]
    fn test_run_creates_release_for_single_crate() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let diff = version_bump_diff("my-crate", "0.1.0", "0.2.0");
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_diff("origin/main", &diff);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should succeed: {:?}", result);
    }

    #[test]
    fn test_run_excludes_proc_macros() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .unpinned_dep("my-macro")
                    .build(),
                CrateBuilder::new("my-macro").proc_macro().build(),
            ],
        );

        let diff = version_bump_diff("my-crate", "0.1.0", "0.2.0");
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_diff("origin/main", &diff);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true, // Use dry-run to see output
        };

        // Should succeed - proc macro is excluded but my-crate is released
        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should succeed: {:?}", result);
    }

    #[test]
    fn test_run_fails_on_invalid_branch() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let git = FakeGitOps::new();
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: Some("not-a-release-branch".to_string()),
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
    fn test_run_fails_on_detached_head() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let git = FakeGitOps::new().with_current_branch("HEAD");
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: None, // Will try to detect from current branch
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("detached HEAD"));
    }

    #[test]
    fn test_run_dry_run_succeeds() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let diff = version_bump_diff("my-crate", "0.1.0", "0.2.0");
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_diff("origin/main", &diff);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Dry-run should succeed: {:?}", result);
    }

    #[test]
    fn test_run_uses_current_branch_when_not_specified() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let diff = version_bump_diff("my-crate", "0.1.0", "0.2.0");
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@0.2.0")
            .with_diff("origin/main", &diff);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: None, // Should detect from current branch
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should use current branch: {:?}", result);
    }
}
