//! Create GitHub releases for tagged crates
//!
//! This command creates GitHub releases for all crates that were tagged
//! as part of a release. It extracts the changelog section for each crate
//! and uses it as the release notes.
//!
//! Proc macros are excluded from GitHub releases - they are implementation
//! details of their parent crate and don't need separate releases.

use crate::cmd::info::extract_version_section;
use crate::cmd::release::manifest::{ManifestEntry, ReleaseManifest};
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::release_plan::create_release_plan_from_git;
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

        let info = ReleaseBranchInfo::from_any_branch(&branch)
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

        let workspace = Workspace::load_from_metadata(ctx)?;

        // Resolve releases: prefer manifest, fall back to git diff.
        let all_releases = self.resolve_releases(ctx, &info)?;

        // Filter out proc macros — they don't get separate GitHub releases.
        let releases_for_github: Vec<_> = all_releases
            .iter()
            .filter(|e| {
                workspace
                    .get_crate(&e.name)
                    .is_some_and(|c| !c.is_proc_macro)
            })
            .collect();

        if releases_for_github.is_empty() {
            bail!("No crates to release (all are proc macros)");
        }

        println!("{}", "Crates to release:".bold());
        for entry in &releases_for_github {
            let tag = format!("{}@{}", entry.name, entry.version);
            println!("  {} ({})", entry.name.cyan(), tag.dimmed());
        }
        println!();

        println!("{}", "Creating releases:".bold());
        for entry in &releases_for_github {
            let tag = format!("{}@{}", entry.name, entry.version);
            let changelog = self.get_changelog(ctx, &entry.name, &entry.version);
            let release_notes = if changelog.is_empty() {
                format!("Release {} v{}", entry.name, entry.version)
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

            let title = format!("{} v{}", entry.name, entry.version);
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

    /// Resolve the crates to release.
    ///
    /// Reads `.release.json` when present; falls back to git diff against
    /// `origin/main` for branches without a manifest.
    fn resolve_releases(
        &self,
        ctx: &Context,
        info: &ReleaseBranchInfo,
    ) -> Result<Vec<ManifestEntry>> {
        if let Some(manifest) = ReleaseManifest::read(ctx)? {
            return Ok(manifest.releases);
        }

        let workspace = Workspace::load_from_metadata(ctx)?;
        let plan = create_release_plan_from_git(
            &workspace,
            &info.primary_crate,
            &*ctx.git,
            "origin/main",
        )?;
        Ok(plan
            .releases
            .into_iter()
            .map(|r| ManifestEntry {
                name: r.name,
                version: r.new_version.to_string(),
            })
            .collect())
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
                is_publishable: crate_info.is_publishable,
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

    /// Set up fake git to show a version bump for a crate
    fn setup_version_bump(git: FakeGitOps, crate_name: &str, old_version: &str) -> FakeGitOps {
        // CrateBuilder uses path format "crates/{name}"
        let cargo_path = format!("crates/{}/Cargo.toml", crate_name);
        let old_cargo = format!(
            "[package]\nname = \"{}\"\nversion = \"{}\"\n",
            crate_name, old_version
        );
        git.with_changed_files(vec![cargo_path.clone()])
            .with_file_content("origin/main", &cargo_path, &old_cargo)
    }

    #[test]
    fn test_run_creates_release_for_single_crate() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("my-crate")
                    .version("0.2.0")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let git = setup_version_bump(
            FakeGitOps::new().with_current_branch("release/my-crate@0.2.0"),
            "my-crate",
            "0.1.0",
        );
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
                    .version("0.2.0")
                    .commit(feat("add feature"))
                    .unpinned_dep("my-macro")
                    .build(),
                CrateBuilder::new("my-macro").proc_macro().build(),
            ],
        );

        let git = setup_version_bump(
            FakeGitOps::new().with_current_branch("release/my-crate@0.2.0"),
            "my-crate",
            "0.1.0",
        );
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
                    .version("0.2.0")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let git = setup_version_bump(
            FakeGitOps::new().with_current_branch("release/my-crate@0.2.0"),
            "my-crate",
            "0.1.0",
        );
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
                    .version("0.2.0")
                    .commit(feat("add feature"))
                    .build(),
            ],
        );

        let git = setup_version_bump(
            FakeGitOps::new().with_current_branch("release/my-crate@0.2.0"),
            "my-crate",
            "0.1.0",
        );
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace);

        let cmd = GithubReleaseCmd {
            branch: None, // Should detect from current branch
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should use current branch: {:?}", result);
    }
}
