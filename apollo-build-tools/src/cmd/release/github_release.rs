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
use crate::services::{Context, ReleaseCreation};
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
    /// Release branch name (e.g. release/jolly-farmer)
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

        let branch_name = ReleaseBranchInfo::from_any_branch(&branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?
            .branch_name;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no releases will be created".yellow()
            );
            println!();
        }

        println!("Creating GitHub releases for: {}", branch_name.cyan());
        println!();

        let workspace = Workspace::load_from_metadata(ctx)?;

        let all_releases = self.resolve_releases(ctx, &branch_name)?;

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
            let tag = workspace.tags.name(&entry.name, &entry.version);
            println!("  {} ({})", entry.name.cyan(), tag.dimmed());
        }
        println!();

        println!("{}", "Creating releases:".bold());
        let mut failed = Vec::new();
        for entry in &releases_for_github {
            let tag = workspace.tags.name(&entry.name, &entry.version);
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
                Ok(ReleaseCreation::Created) => println!("{}", "created".green()),
                Ok(ReleaseCreation::AlreadyExists) => {
                    println!("{}", "already exists".yellow())
                }
                Err(e) => {
                    println!("{} ({})", "failed".red(), e);
                    failed.push(tag);
                }
            }
        }

        if !failed.is_empty() {
            bail!("Failed to create GitHub releases: {}", failed.join(", "));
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

    fn resolve_releases(&self, ctx: &Context, branch: &str) -> Result<Vec<ManifestEntry>> {
        ReleaseManifest::read(ctx)?
            .ok_or_else(|| miette::miette!("No .release.json found on branch '{}'", branch))
            .map(|m| m.releases)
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

    fn manifest_json(crate_name: &str, version: &str) -> String {
        format!(
            r#"{{"branch":"release/{name}@{v}","primary_crate":"{name}","version":"{v}","releases":[{{"name":"{name}","version":"{v}"}}]}}"#,
            name = crate_name,
            v = version
        )
    }

    fn test_context_with_workspace(
        git: FakeGitOps,
        github: FakeGithubOps,
        workspace: &crate::workspace::Workspace,
        fs: FakeFileOps,
    ) -> Context {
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
                self_dependency_tables: Vec::new(),
            });
        }

        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            fs,
            metadata,
            FakeSemverOps::new(),
        )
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

        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");
        let manifest = manifest_json("my-crate", "0.2.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace, fs);

        let cmd = GithubReleaseCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should succeed: {:?}", result);
    }

    fn two_crate_context(github: FakeGithubOps) -> Context {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a").version("0.2.0").build(),
                CrateBuilder::new("crate-b").version("0.3.0").build(),
            ],
        );
        let manifest = r#"{"branch":"release/crate-a@0.2.0","primary_crate":"crate-a","version":"0.2.0","releases":[{"name":"crate-a","version":"0.2.0"},{"name":"crate-b","version":"0.3.0"}]}"#;
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest)]);
        test_context_with_workspace(FakeGitOps::new(), github, &workspace, fs)
    }

    fn release_cmd() -> GithubReleaseCmd {
        GithubReleaseCmd {
            branch: Some("release/crate-a@0.2.0".to_string()),
            dry_run: false,
        }
    }

    #[test]
    fn test_run_fails_naming_the_release_github_rejected() {
        let github = FakeGithubOps::new().with_failing_release("crate-a@0.2.0");
        let github_ref = github.clone();
        let ctx = two_crate_context(github);

        let err = release_cmd().run(&ctx).unwrap_err().to_string();

        assert!(err.contains("crate-a@0.2.0"), "got: {err}");
        assert!(!err.contains("crate-b"), "got: {err}");
        let created: Vec<_> = github_ref
            .created_releases()
            .into_iter()
            .map(|(tag, _, _)| tag)
            .collect();
        assert_eq!(
            created,
            vec!["crate-b@0.3.0"],
            "later releases are still attempted after a failure"
        );
    }

    #[test]
    fn test_run_succeeds_when_releases_already_exist() {
        let github = FakeGithubOps::new()
            .with_existing_release("crate-a@0.2.0")
            .with_existing_release("crate-b@0.3.0");
        let ctx = two_crate_context(github);

        assert!(release_cmd().run(&ctx).is_ok());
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

        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");
        let manifest = manifest_json("my-crate", "0.2.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace, fs);

        let cmd = GithubReleaseCmd {
            branch: Some("release/my-crate@0.2.0".to_string()),
            dry_run: true,
        };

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
        let ctx =
            test_context_with_workspace(git, FakeGithubOps::new(), &workspace, FakeFileOps::new());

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
        let ctx =
            test_context_with_workspace(git, FakeGithubOps::new(), &workspace, FakeFileOps::new());

        let cmd = GithubReleaseCmd {
            branch: None,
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

        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");
        let manifest = manifest_json("my-crate", "0.2.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace, fs);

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

        let git = FakeGitOps::new().with_current_branch("release/my-crate@0.2.0");
        let manifest = manifest_json("my-crate", "0.2.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = test_context_with_workspace(git, FakeGithubOps::new(), &workspace, fs);

        let cmd = GithubReleaseCmd {
            branch: None,
            dry_run: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "Should use current branch: {:?}", result);
    }
}
