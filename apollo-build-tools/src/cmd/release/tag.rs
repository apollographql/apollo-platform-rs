//! Create git tags for a release
//!
//! This command is used by CI to tag releases after the prep PR is merged.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::services::Context;
use crate::support::git;
use crate::support::release_settings::ReleaseSettings;
use crate::support::self_dependency::validate_no_self_dependencies;
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{Result, bail};
use regex::Regex;
use semver::Version;

/// Create git tags for a release
///
/// This command is used by CI. After the prep PR is merged,
/// CI calls this command to create git tags for all crates in the release.
///
/// By default, tags are created locally only (safe for CI pre-build).
/// Use `--push` to also push tags to the remote after CI passes.
#[derive(Args)]
pub(crate) struct TagCmd {
    /// Release branch name (optional, detected from current checkout)
    pub branch: Option<String>,

    /// Push tags to remote after creating them (default: local only)
    #[arg(long)]
    pub push: bool,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,
}

impl TagCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Get branch from argument or detect from current checkout
        let branch = match &self.branch {
            Some(b) => b.clone(),
            None => ctx.git.current_branch()?,
        };

        let settings = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?;
        // Determine if this is an RC or final tag based on branch name
        if branch.ends_with("-rc") {
            self.tag_rc(ctx, &settings, &branch)
        } else if branch.ends_with("-prep") {
            self.tag_prep_branch(ctx, &settings, &branch)
        } else {
            self.tag_final(ctx, &settings, &branch)
        }
    }

    /// Tag from a prep branch
    fn tag_prep_branch(
        &self,
        ctx: &Context,
        settings: &ReleaseSettings,
        branch: &str,
    ) -> Result<()> {
        let base_branch = branch
            .strip_suffix("-prep")
            .ok_or_else(|| miette::miette!("Invalid prep branch name: {}", branch))?;

        ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        ctx.git.checkout(branch)?;

        let manifest = ReleaseManifest::read(ctx)?
            .ok_or_else(|| miette::miette!("No .release.json found on branch '{}'", base_branch))?;
        let tags: Vec<String> = manifest
            .releases
            .iter()
            .map(|e| settings.tags.name(&e.name, &e.version))
            .collect();
        self.handle_tags(ctx, &tags)
    }

    /// Tag an RC release
    fn tag_rc(&self, ctx: &Context, settings: &ReleaseSettings, branch: &str) -> Result<()> {
        let base_branch = branch
            .strip_suffix("-rc")
            .ok_or_else(|| miette::miette!("Invalid RC branch name: {}", branch))?;

        ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", base_branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        ctx.git.checkout(branch)?;

        let workspace = Workspace::load_from_metadata(ctx)?;
        let manifest = ReleaseManifest::read(ctx)?
            .ok_or_else(|| miette::miette!("No .release.json found on branch '{}'", base_branch))?;
        let primary_crate = manifest.primary_crate.clone();

        let current_rc = self.get_current_rc_number(ctx, settings, &workspace, &primary_crate)?;

        println!("Tagging RC.{} for release '{}'...", current_rc, base_branch);
        println!();

        let tags: Vec<String> = manifest
            .releases
            .iter()
            .map(|entry| {
                let final_version =
                    Version::parse(&entry.version).unwrap_or_else(|_| Version::new(0, 0, 0));
                let rc_version = settings.prerelease.version(&final_version, current_rc);
                settings.tags.name(&entry.name, rc_version)
            })
            .collect();

        self.handle_tags(ctx, &tags)
    }

    /// Tag a final release
    fn tag_final(&self, ctx: &Context, settings: &ReleaseSettings, branch: &str) -> Result<()> {
        let info = ReleaseBranchInfo::parse(branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Tags will be created locally but not pushed".yellow()
            );
            println!();
        }

        if git::has_uncommitted_changes(&*ctx.git)? {
            bail!("Working directory has uncommitted changes. Commit or stash them first.");
        }

        ctx.git.checkout(&info.branch_name)?;

        println!("Tagging final release for '{}'...", info.branch_name);
        println!();

        let manifest = ReleaseManifest::read(ctx)?
            .ok_or_else(|| miette::miette!("No .release.json found on branch '{}'", branch))?;
        let tags: Vec<String> = manifest
            .releases
            .iter()
            .map(|e| settings.tags.name(&e.name, &e.version))
            .collect();
        self.handle_tags(ctx, &tags)?;

        if self.push {
            println!();
            println!("Next steps:");
            println!(
                "  1. Merge {} to {} (merge-back)",
                info.branch_name, settings.branches.trunk
            );
            println!("  2. Delete release branches after the merge-back");
        }

        Ok(())
    }

    /// Create or push tags, skipping any that already exist.
    fn handle_tags(&self, ctx: &Context, tags: &[String]) -> Result<()> {
        // A self-dependency stops publishing, so tagging first would leave tags on a commit that
        // never publishes
        validate_no_self_dependencies(&*ctx.metadata)?;

        if self.push {
            println!("{}", "Creating and pushing tags:".bold());
            let mut any_created = false;
            for tag in tags {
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
                println!("{}", "Tags pushed successfully!".green().bold());
            } else {
                println!("{}", "All tags already exist, nothing to push.".yellow());
            }
        } else {
            println!("{}", "Creating local tags:".bold());
            for tag in tags {
                if ctx.git.tag_exists(tag)? {
                    println!("  {} {}", tag.cyan(), "(already exists)".dimmed());
                } else {
                    println!("  {}", tag.cyan());
                    ctx.git.create_tag(tag)?;
                }
            }

            println!();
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
        settings: &ReleaseSettings,
        workspace: &Workspace,
        primary_crate: &str,
    ) -> Result<u32> {
        let workspace_root = ctx.workspace_root();
        let crate_info = workspace
            .get_crate(primary_crate)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", primary_crate))?;

        let cargo_toml_path = workspace_root.join(&crate_info.path).join("Cargo.toml");
        let content = ctx.fs.read(&cargo_toml_path)?;

        let re = Regex::new(r#"version\s*=\s*"([^"]+)""#)
            .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        let version_str = re
            .captures(&content)
            .and_then(|caps| caps.get(1))
            .map(|m| m.as_str())
            .ok_or_else(|| miette::miette!("Could not find version in Cargo.toml"))?;

        Version::parse(version_str)
            .ok()
            .and_then(|version| settings.prerelease.number(&version))
            .ok_or_else(|| {
                miette::miette!(
                    "Version '{}' does not appear to be an RC version (expected -{}.N suffix)",
                    version_str,
                    settings.prerelease.identifier
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, GitOps};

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

    fn full_test_context(git: FakeGitOps, fs: FakeFileOps, metadata: FakeMetadataOps) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    /// Git state for a release branch with `my-crate` bumped from 0.9.0 → 1.0.0.
    fn git_with_bumped_crate(branch: &str) -> FakeGitOps {
        let old_toml = "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n";
        FakeGitOps::new()
            .with_current_branch(branch)
            .with_branches([branch])
            .with_changed_files(["crates/my-crate/Cargo.toml"])
            .with_file_content("origin/main", "crates/my-crate/Cargo.toml", old_toml)
    }

    fn metadata_at(version: &str) -> FakeMetadataOps {
        FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version(version))
    }

    #[test]
    fn test_tag_invalid_branch_name() {
        let git = FakeGitOps::new().with_current_branch("not-a-release-branch");
        let ctx = test_context(git);

        let cmd = TagCmd {
            branch: None,
            push: false,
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
    fn test_tag_invalid_rc_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-rc");
        let ctx = test_context(git);

        let result = TagCmd {
            branch: None,
            push: false,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Invalid"));
    }

    #[test]
    fn test_tag_invalid_prep_branch_name() {
        let git = FakeGitOps::new().with_current_branch("invalid-prep");
        let ctx = test_context(git);

        let result = TagCmd {
            branch: None,
            push: false,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("Invalid"));
    }

    fn manifest_for(version: &str) -> String {
        format!(
            r#"{{"branch":"release/my-crate@{v}","primary_crate":"my-crate","version":"{v}","releases":[{{"name":"my-crate","version":"{v}"}}]}}"#,
            v = version
        )
    }

    #[test]
    fn test_tag_creates_local_tags_for_final_release() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let manifest = manifest_for("1.0.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = full_test_context(git, fs, metadata_at("1.0.0"));

        let result = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: false,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_skips_already_existing_tag() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0").with_tags(["my-crate@1.0.0"]);
        let manifest = manifest_for("1.0.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = full_test_context(git, fs, metadata_at("1.0.0"));

        assert!(
            TagCmd {
                branch: Some("release/my-crate@1.0.0".to_string()),
                push: false,
                dry_run: false
            }
            .run(&ctx)
            .is_ok()
        );
    }

    #[test]
    fn test_tag_push_pushes_tags_to_remote() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let manifest = manifest_for("1.0.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let ctx = full_test_context(git, fs, metadata_at("1.0.0"));

        let result = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: true,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_rc_creates_rc_tags() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0-rc");
        let cargo_toml = "[package]\nname = \"my-crate\"\nversion = \"1.0.0-rc.1\"\n";
        let manifest = manifest_for("1.0.0");
        let fs = FakeFileOps::with_files([
            ("/test/workspace/crates/my-crate/Cargo.toml", cargo_toml),
            ("/test/workspace/.release.json", manifest.as_str()),
        ]);

        let ctx = full_test_context(git, fs, metadata_at("1.0.0-rc.1"));

        let result = TagCmd {
            branch: Some("release/my-crate@1.0.0-rc".to_string()),
            push: false,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_tag_fails_when_no_manifest_found() {
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"]);
        let ctx = full_test_context(git, FakeFileOps::new(), metadata_at("1.0.0"));

        let result = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: false,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_err());
        assert!(
            result.unwrap_err().to_string().contains("No .release.json"),
            "expected manifest error"
        );
    }

    #[test]
    fn test_tag_uses_manifest_when_present() {
        // Manifest present → tags derived from manifest, no git diff needed.
        let git = FakeGitOps::new()
            .with_current_branch("release/my-crate@1.0.0")
            .with_branches(["release/my-crate@1.0.0"]);
        // No changed_files set — git diff would return empty / error without the manifest.
        let manifest_json = r#"{"primary_crate":"my-crate","version":"1.0.0","releases":[{"name":"my-crate","version":"1.0.0"}]}"#;
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest_json)]);
        let git_ref = git.clone();
        let ctx = full_test_context(git, fs, metadata_at("1.0.0"));

        let result = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: true,
            dry_run: false,
        }
        .run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
        assert!(
            git_ref
                .pushed_tags()
                .contains(&"my-crate@1.0.0".to_string()),
            "expected my-crate@1.0.0 pushed, got: {:?}",
            git_ref.pushed_tags()
        );
    }

    #[test]
    fn test_tag_creates_no_tag_when_a_crate_depends_on_itself() {
        let git = git_with_bumped_crate("release/my-crate@1.0.0");
        let git_ref = git.clone();
        let manifest = manifest_for("1.0.0");
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", manifest.as_str())]);
        let metadata = FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate")
                .with_version("1.0.0")
                .with_self_dependency("dev-dependencies"),
        );
        let ctx = full_test_context(git, fs, metadata);

        let err = TagCmd {
            branch: Some("release/my-crate@1.0.0".to_string()),
            push: true,
            dry_run: false,
        }
        .run(&ctx)
        .unwrap_err()
        .to_string();
        assert!(err.contains("my-crate lists itself"), "got: {err}");
        assert!(!git_ref.tag_exists("my-crate@1.0.0").unwrap());
        assert!(git_ref.pushed_tags().is_empty());
    }
}
