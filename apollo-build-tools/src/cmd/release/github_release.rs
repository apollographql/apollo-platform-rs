//! Create GitHub releases for tagged crates
//!
//! This command creates GitHub releases for all crates that were tagged
//! as part of a release. It extracts the changelog section for each crate
//! and uses it as the release notes.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::core::services::Context;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use std::path::Path;
use std::process::Command;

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
        let workspace_root = ctx.workspace_root();
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => self.detect_current_branch(workspace_root)?,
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
        let tags = self.find_release_tags(workspace_root, &version_str)?;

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

            match self.create_release(
                workspace_root,
                tag,
                crate_name,
                &version_str,
                &release_notes,
            ) {
                Ok(_) => println!("{}", "created".green()),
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

    /// Detect the current git branch
    fn detect_current_branch(&self, workspace_root: &Path) -> Result<String> {
        let output = Command::new("git")
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!("Failed to detect current branch");
        }

        let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();

        if branch.is_empty() || branch == "HEAD" {
            bail!("Not on a branch (detached HEAD). Please specify a branch name.");
        }

        Ok(branch)
    }

    /// Find all release tags for a given version (excluding RC tags)
    fn find_release_tags(&self, workspace_root: &Path, version: &str) -> Result<Vec<String>> {
        // Tags use format: crate-name@version (e.g., apollo-errors@0.2.0)
        let output = Command::new("git")
            .args(["tag", "--list", &format!("*@{}", version)])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            bail!("Failed to list tags");
        }

        let tags: Vec<String> = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter(|tag| !tag.contains("-rc."))
            .map(|s| s.to_string())
            .collect();

        Ok(tags)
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

    /// Create a GitHub release for a tag
    fn create_release(
        &self,
        workspace_root: &Path,
        tag: &str,
        crate_name: &str,
        version: &str,
        notes: &str,
    ) -> Result<()> {
        let title = format!("{} v{}", crate_name, version);

        let output = Command::new("gh")
            .args([
                "release",
                "create",
                tag,
                "--title",
                &title,
                "--notes",
                notes,
                "--latest=false",
            ])
            .current_dir(workspace_root)
            .output()
            .into_diagnostic()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            // Check if release already exists
            if stderr.contains("already exists") {
                return Err(miette::miette!("already exists"));
            }
            bail!("Failed to create release: {}", stderr);
        }

        Ok(())
    }
}
