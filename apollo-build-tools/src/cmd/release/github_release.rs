//! Create GitHub releases for tagged crates
//!
//! This command creates GitHub releases for all crates that were tagged
//! as part of a release. It extracts the changelog section for each crate
//! and uses it as the release notes.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};

/// Create GitHub releases for all tagged crates (CI only)
///
/// This command is called by CI after tags have been pushed.
/// It creates a GitHub release for each tag with the changelog as release notes.
#[derive(Args)]
pub struct GithubReleaseCmd {
    /// Release branch name (e.g., release/apollo-errors@0.2.0)
    /// If not specified, detects from current git branch.
    pub branch: Option<String>,

    /// Dry-run mode: show what would happen without creating releases
    #[arg(long)]
    pub dry_run: bool,
}

impl GithubReleaseCmd {
    pub fn run(&self, ctx: &Context) -> Result<()> {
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

        let info = ReleaseBranchInfo::parse(&branch)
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

        let version_str = info.version.to_string();

        // Find all tags matching this version (excluding RC tags)
        let tags = self.find_release_tags(ctx, &version_str)?;

        if tags.is_empty() {
            bail!(
                "No tags found for version {}. Ensure tags have been pushed.",
                version_str
            );
        }

        println!("{}", "Tags found:".bold());
        for tag in &tags {
            println!("  {}", tag.cyan());
        }
        println!();

        println!("{}", "Creating releases:".bold());
        for tag in &tags {
            // Extract crate name from tag (e.g., "apollo-errors@0.2.0" -> "apollo-errors")
            let crate_name = tag
                .strip_suffix(&format!("@{}", version_str))
                .unwrap_or(tag);

            // Get changelog for this crate/version
            let changelog = self.get_changelog(ctx, crate_name, &version_str);

            let release_notes = if changelog.is_empty() {
                format!("Release {} v{}", crate_name, version_str)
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

            let title = format!("{} v{}", crate_name, version_str);
            match ctx.github.release_create(tag, &title, &release_notes) {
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

    /// Find all release tags for a given version (excluding RC tags)
    fn find_release_tags(&self, ctx: &Context, version: &str) -> Result<Vec<String>> {
        self.find_release_tags_internal(&*ctx.git, version)
    }

    /// Internal helper for finding release tags (used by tests)
    fn find_release_tags_internal(
        &self,
        git: &dyn crate::services::GitOps,
        version: &str,
    ) -> Result<Vec<String>> {
        // Tags use format: crate-name@version (e.g., apollo-errors@0.2.0)
        let pattern = format!("*@{}", version);
        let tags = git.tags(&pattern)?;

        let filtered_tags: Vec<String> = tags
            .into_iter()
            .filter(|tag| !tag.contains("-rc."))
            .collect();

        Ok(filtered_tags)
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
    use crate::services::Context;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(git: FakeGitOps, github: FakeGithubOps, fs: FakeFileOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_find_release_tags_filters_rc() {
        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: true,
        };

        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0".to_string(),
            "other-crate@0.2.0".to_string(),
            "apollo-errors@0.2.0-rc.1".to_string(), // Should be filtered out
        ]);

        let tags = cmd.find_release_tags_internal(&git, "0.2.0").unwrap();

        // RC tags should be filtered out
        assert_eq!(tags.len(), 2);
        assert!(tags.contains(&"apollo-errors@0.2.0".to_string()));
        assert!(tags.contains(&"other-crate@0.2.0".to_string()));
        assert!(!tags.iter().any(|t| t.contains("-rc.")));
    }

    #[test]
    fn test_find_release_tags_empty() {
        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: true,
        };

        let git = FakeGitOps::new();

        let tags = cmd.find_release_tags_internal(&git, "0.2.0").unwrap();
        assert!(tags.is_empty());
    }

    #[test]
    fn test_run_creates_releases_for_tags() {
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0".to_string(),
            "apollo-cache@0.2.0".to_string(),
        ]);
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        // Command succeeds and processes both tags
        let result = cmd.run(&ctx);
        assert!(
            result.is_ok(),
            "Should succeed creating releases: {:?}",
            result
        );
    }

    #[test]
    fn test_run_creates_releases_for_multiple_crates() {
        // Multiple crates released together
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0".to_string(),
            "apollo-cache@0.2.0".to_string(),
            "apollo-derive@0.2.0".to_string(),
        ]);
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(
            result.is_ok(),
            "Should handle multiple crates: {:?}",
            result
        );
    }

    #[test]
    fn test_run_dry_run_succeeds_without_creating_releases() {
        let git = FakeGitOps::new().with_tags(vec!["apollo-errors@0.2.0".to_string()]);
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: true,
        };

        // Dry-run completes successfully (doesn't create actual releases)
        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Dry-run should succeed");
    }

    #[test]
    fn test_run_fails_when_no_tags_found() {
        let git = FakeGitOps::new(); // No tags
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: Some("release/apollo-errors@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("No tags found"));
    }

    #[test]
    fn test_run_fails_on_invalid_branch() {
        let ctx = test_context(FakeGitOps::new(), FakeGithubOps::new(), FakeFileOps::new());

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
        let git = FakeGitOps::new().with_current_branch("HEAD");
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: None, // Will try to detect from current branch
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("detached HEAD"));
    }

    #[test]
    fn test_run_uses_current_branch_when_not_specified() {
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_tags(vec!["my-crate@1.0.0".to_string()]);
        let ctx = test_context(git, FakeGithubOps::new(), FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: None, // Should detect from current branch
            dry_run: false,
        };

        // Should detect branch and create release
        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should use current branch: {:?}", result);
    }
}
