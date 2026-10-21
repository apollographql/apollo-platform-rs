//! Update prep branch from release branch state
//!
//! This command is primarily used by CI. When someone pushes to a release branch,
//! CI calls this command to merge the release branch into the prep branch
//! (preserving changelog curation).

use crate::changelog_rollup::{ChangelogCollector, ChangelogRollup};
use crate::cmd::publish_external::build_version;
use crate::cmd::release::manifest::{Pick, ReleaseManifest};
use crate::cmd::release::start::ReleaseBranchInfo;
use crate::commits::CommitParser;
use crate::release_plan::{ReleasePlan, create_release_plan_with_additions};
use crate::services::Context;
use crate::support::config::ReleaseConfig;
use crate::support::git;
use crate::support::release_settings::ReleaseSettings;
use crate::support::self_dependency::validate_no_self_dependencies;
use crate::version::{
    normalize_internal_dependencies, update_cargo_toml_version, update_git_deps_to_registry,
    update_workspace_dependency_version,
};
use crate::workspace::Workspace;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;

/// Update prep branch from current release branch state
///
/// This command is primarily used by CI. When someone pushes to a release branch,
/// CI calls this command to merge the release branch into the prep branch
/// (preserving changelog curation).
#[derive(Args)]
pub(crate) struct PrepCmd {
    /// Crates to release (comma-separated crate@version, first is primary).
    /// Optional when `.release.json` is present on the branch; required otherwise.
    #[arg(long, value_name = "RELEASES")]
    pub releases: Option<String>,

    /// Dry-run mode: show what would happen without making changes
    #[arg(long)]
    pub dry_run: bool,

    /// Create or update the prep PR after updating the branch
    #[arg(long)]
    pub create_pr: bool,
}

/// Parsed release entry (crate name and version)
#[derive(Debug, Clone)]
struct ReleaseEntry {
    name: String,
    version: Version,
}

impl PrepCmd {
    /// Parse the releases string into a list of ReleaseEntry
    fn parse_releases(releases_str: &str) -> Result<Vec<ReleaseEntry>> {
        let mut entries = Vec::new();
        for part in releases_str.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (name, version_str) = part.rsplit_once('@').ok_or_else(|| {
                miette::miette!("Invalid release format '{}': expected crate@version", part)
            })?;
            let version = Version::parse(version_str).map_err(|e| {
                miette::miette!("Invalid version '{}' in '{}': {}", version_str, part, e)
            })?;
            entries.push(ReleaseEntry {
                name: name.to_string(),
                version,
            });
        }
        if entries.is_empty() {
            bail!("No releases specified");
        }
        Ok(entries)
    }

    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Read manifest if present. On branches created by `release start` it is
        // already there; on old-format branches it may be absent.
        let existing_manifest = ReleaseManifest::read(ctx)?;

        // Determine the release branch name: prefer the manifest (authoritative),
        // fall back to the current git branch for pre-manifest branches.
        let branch_name = if let Some(ref m) = existing_manifest
            && !m.branch.is_empty()
        {
            m.branch.clone()
        } else {
            ctx.git.current_branch()?
        };

        // Determine primary crate and version: prefer manifest, fall back to
        // --releases arg for old-format branches.
        let (primary_name, primary_version): (String, Version) =
            if let Some(ref m) = existing_manifest {
                let v = Version::parse(&m.version)
                    .map_err(|e| miette::miette!("Invalid version in manifest: {e}"))?;
                (m.primary_crate.clone(), v)
            } else {
                let releases_str = self.releases.as_deref().ok_or_else(|| {
                    miette::miette!("--releases required when .release.json is absent")
                })?;
                let releases = Self::parse_releases(releases_str)?;
                let p = &releases[0];
                (p.name.clone(), p.version.clone())
            };

        // Check if release is already complete (tag exists)
        let release_tag = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
            .tags
            .name(&primary_name, &primary_version);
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

        let info = ReleaseBranchInfo::parse(&branch_name)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch_name))?;

        // Ask GitHub whether the prep PR merged. The release branch alone can't
        // tell: the merge commit's title depends on the merge method and squash
        // settings, and a crate's first release keeps its current version, so
        // the release versions can be on the branch before the prep PR exists.
        let merged_pr = ctx
            .github
            .pr_list_by_head(&info.prep_branch_name(), "merged")?;
        if merged_pr.is_some_and(|pr| pr.merged_at.is_some()) {
            println!(
                "{}",
                "Prep PR has been merged. Run 'release ship' to complete the release.".green()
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

        println!("Updating prep branch for: {}", branch_name.cyan());
        println!();

        // Store the current branch to return to it later
        let original_branch = ctx.git.current_branch()?;

        // Ensure we're on the release branch
        ctx.git.checkout(&branch_name)?;

        // Stop before any manifest is rewritten if a crate depends on itself
        validate_no_self_dependencies(&*ctx.metadata)?;

        // Load workspace and build release plan
        let workspace = Workspace::load_from_metadata(ctx)?;

        let additional: Vec<String> = if let Some(ref m) = existing_manifest {
            m.releases
                .iter()
                .filter(|e| e.name != primary_name)
                .map(|e| e.name.clone())
                .collect()
        } else {
            let releases_str = self.releases.as_deref().unwrap_or("");
            Self::parse_releases(releases_str)
                .unwrap_or_default()
                .into_iter()
                .skip(1)
                .map(|r| r.name)
                .collect()
        };

        let mut plan = create_release_plan_with_additions(&workspace, &primary_name, &additional)?;

        // Override versions from manifest or --releases
        if let Some(ref m) = existing_manifest {
            for entry in &m.releases {
                if let Ok(v) = Version::parse(&entry.version) {
                    plan.override_crate_version(&entry.name, v);
                }
            }
        } else if let Some(ref releases_str) = self.releases {
            for entry in Self::parse_releases(releases_str).unwrap_or_default() {
                plan.override_crate_version(&entry.name, entry.version);
            }
        }

        let crate_names: Vec<String> = plan.releases.iter().map(|r| r.name.clone()).collect();
        let crate_list = crate_names.join(", ");

        // Build the canonical manifest for this update run. If one already exists
        // (new-format branches), we reuse it; otherwise we construct one from the
        // plan so the downstream methods always have a manifest to read from.
        let manifest = existing_manifest.unwrap_or_else(|| {
            ReleaseManifest::from_plan(
                &branch_name,
                &primary_name,
                &primary_version.to_string(),
                &plan,
            )
        });

        // On the initial run (before the prep branch exists), write/update the
        // manifest so it's available on the branch for subsequent steps.
        if !self.dry_run {
            let prep_branch = info.prep_branch_name();
            let is_initial = !ctx.git.branch_exists(&prep_branch)?
                && !ctx.git.remote_branch_exists(&prep_branch)?;
            if is_initial {
                manifest.write(ctx)?;
                if git::has_uncommitted_changes(&*ctx.git)? {
                    ctx.git.add_all()?;
                    ctx.git.commit("chore: add release manifest")?;
                    ctx.git.push(false)?;
                }
            }
        }

        // Update prep branch (merge to preserve changelog curation)
        self.update_prep_branch(ctx, &info, &manifest, &workspace, &plan, &crate_list)?;

        // Create or update the PR if requested
        if self.create_pr {
            self.create_or_update_pr(ctx, &info, &manifest, &plan)?;
        }

        // Return to original branch
        if original_branch != branch_name {
            ctx.git.checkout(&original_branch)?;
        } else {
            ctx.git.checkout(&branch_name)?;
        }

        println!();
        println!("{}", "Prep branch updated successfully!".green().bold());

        Ok(())
    }

    /// Create or update the prep PR
    fn create_or_update_pr(
        &self,
        ctx: &Context,
        info: &ReleaseBranchInfo,
        manifest: &ReleaseManifest,
        plan: &crate::release_plan::ReleasePlan,
    ) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        let prep_branch = info.prep_branch_name();

        println!();
        println!("{}", "Managing prep PR:".bold());

        // Generate the PR body
        let pr_body = self.generate_pr_body(manifest, plan);
        let pr_title = format!("release: {} v{}", manifest.primary_crate, manifest.version);

        // Check if PR already exists
        if let Some(pr_number) = ctx.github.pr_list(&info.branch_name, &prep_branch)? {
            println!(
                "  PR #{} exists for {} → {}",
                pr_number.to_string().cyan(),
                prep_branch,
                info.branch_name
            );

            if self.dry_run {
                println!("  {} Would update PR body", "[dry-run]".yellow());
            } else {
                // Update the PR body with latest release plan
                println!("  Updating PR body...");
                ctx.github.pr_edit_body(pr_number, &pr_body)?;
            }

            println!("  {}", "✓".green());
            return Ok(());
        }

        if self.dry_run {
            println!(
                "  {} Would create PR: {} → {}",
                "[dry-run]".yellow(),
                prep_branch,
                info.branch_name
            );
            return Ok(());
        }

        // Create the PR
        println!("  Creating PR: {} → {}", prep_branch, info.branch_name);

        let pr_url = ctx
            .github
            .pr_create(&info.branch_name, &prep_branch, &pr_title, &pr_body)?;
        println!("  Created: {}", pr_url.cyan());

        // Push an empty commit to trigger CI on the new PR
        println!("  Triggering CI with empty commit...");
        ctx.git.checkout(&prep_branch)?;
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

    /// Generate the PR body with release plan details
    fn generate_pr_body(
        &self,
        manifest: &ReleaseManifest,
        plan: &crate::release_plan::ReleasePlan,
    ) -> String {
        // Build releases section (parseable by CI via RELEASES markers)
        let release_lines: Vec<String> = plan
            .releases
            .iter()
            .map(|r| {
                let bump_desc = match r.actual_bump() {
                    crate::commits::BumpLevel::Major => "major",
                    crate::commits::BumpLevel::Minor => "minor",
                    crate::commits::BumpLevel::Patch => "patch",
                    crate::commits::BumpLevel::None => "no change",
                };
                format!(
                    "- `{}@{}` ({} → {}, {}) — {}",
                    r.name,
                    r.new_version,
                    r.current_version,
                    r.new_version,
                    bump_desc,
                    r.reason.description()
                )
            })
            .collect();

        format!(
            r#"## Summary

Final release for **{}** v{}

This PR contains the final version bumps and curated changelog.

## Releases

<!-- RELEASES_START -->
{}
<!-- RELEASES_END -->

## Instructions

**After merging this PR, run `release ship` to trigger the ship workflow.**

The Release Ship workflow will:
- Create git tags for all crates
- Create GitHub releases with changelogs
- Publish to crates.io (if configured)

---
*This PR was created by `apollo-build-tools release ci prep`*"#,
            manifest.primary_crate,
            manifest.version,
            release_lines.join("\n")
        )
    }

    /// Update the prep branch by merging the release branch into it
    fn update_prep_branch(
        &self,
        ctx: &Context,
        info: &ReleaseBranchInfo,
        manifest: &ReleaseManifest,
        workspace: &Workspace,
        plan: &crate::release_plan::ReleasePlan,
        crate_list: &str,
    ) -> Result<()> {
        let workspace_root = ctx.workspace_root();
        println!("{}", "Updating prep branch (merge):".bold());

        let prep_branch = info.prep_branch_name();
        println!("  Branch: {}", prep_branch.cyan());

        let local_exists = ctx.git.branch_exists(&prep_branch)?;
        let remote_exists = ctx.git.remote_branch_exists(&prep_branch)?;

        if !local_exists && !remote_exists {
            // Branch doesn't exist anywhere - create it fresh
            println!("  {} Prep branch does not exist, creating...", "!".yellow());
            if self.dry_run {
                println!("  {} Would create prep branch", "[dry-run]".yellow());
                return Ok(());
            }

            // Create prep branch from release branch
            ctx.git.create_branch(&prep_branch)?;
            let pending = pending_changesets(ctx, workspace, plan)?;

            // Load publish config for dependency updates
            let config = ReleaseConfig::load(workspace_root, &ctx.publish, &*ctx.fs)?;

            // Build version map for dependency updates
            // Start with crates being released
            let mut version_map: HashMap<String, Version> = plan
                .releases
                .iter()
                .map(|r| (r.name.clone(), r.new_version.clone()))
                .collect();

            // Also include unpinned path deps that have published versions
            // This handles deps that aren't being released but need to be pinned
            for release in &plan.releases {
                if let Some(crate_info) = workspace.get_crate(&release.name) {
                    for (dep_name, state) in &crate_info.internal_deps {
                        if state.is_unpinned()
                            && !version_map.contains_key(dep_name)
                            && let Some(dep_info) = workspace.get_crate(dep_name)
                            && let Some(version) = workspace.last_release(dep_info)
                        {
                            version_map.insert(dep_name.clone(), version);
                        }
                    }
                }
            }

            // Build map of external git deps -> published versions
            // Include ALL crates from each external dep, not just the primary name
            let external_versions: HashMap<String, Version> = plan
                .external_deps
                .iter()
                .flat_map(|dep| {
                    let version = build_version(&dep.base_version, dep.short_commit()).ok();
                    dep.crates.iter().filter_map(move |crate_name| {
                        version.clone().map(|v| (crate_name.clone(), v))
                    })
                })
                .collect();

            // Build set of internal crates being released for normalization
            let internal_crates: HashSet<String> = version_map.keys().cloned().collect();
            let workspace_toml = workspace_root.join("Cargo.toml");

            // Update versions to final, normalize dependencies, and roll up changelogs
            let rollup = ChangelogRollup::new(ctx)?;
            for release in &plan.releases {
                let crate_info = workspace.get_crate(&release.name).unwrap();
                let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

                // Update crate version
                update_cargo_toml_version(&cargo_toml, &release.new_version, &*ctx.fs)?;

                // Update version in workspace dependencies (centralized version management)
                // This will create the entry if it doesn't exist
                update_workspace_dependency_version(
                    &workspace_toml,
                    &release.name,
                    &crate_info.path.to_string_lossy(),
                    &release.new_version,
                    Some(config.publish()),
                    &*ctx.fs,
                )?;

                // Normalize internal deps to workspace = true (removes version/path overrides)
                normalize_internal_dependencies(&cargo_toml, &internal_crates, &*ctx.fs)?;

                // Update external git dependencies to registry versions
                if !external_versions.is_empty()
                    && let Some(registry_name) = &ctx.publish.registry_name
                {
                    update_git_deps_to_registry(
                        &cargo_toml,
                        &external_versions,
                        registry_name,
                        &*ctx.fs,
                    )?;
                }

                // Roll up changelog
                let crate_path = workspace_root.join(&crate_info.path);
                rollup.rollup(
                    &crate_path,
                    &release.new_version.to_string(),
                    false,
                    &*ctx.fs,
                )?;
            }

            // Normalize dependencies in crates that aren't being released
            for repin in &plan.repin_only {
                if let Some(crate_info) = workspace.get_crate(&repin.crate_name) {
                    let cargo_toml = workspace_root.join(&crate_info.path).join("Cargo.toml");

                    // Normalize internal deps to workspace = true
                    normalize_internal_dependencies(&cargo_toml, &internal_crates, &*ctx.fs)?;
                }
            }

            record_release_contents(ctx, info, manifest, pending)?;

            // Commit and push
            let final_msg = format!("release: {} v{}", crate_list, manifest.version);
            ctx.git.add_all()?;
            if git::has_uncommitted_changes(&*ctx.git)? {
                ctx.git.commit(&final_msg)?;
            }
            ctx.git.push(self.dry_run)?;
        } else {
            // Branch exists (locally and/or remotely) - merge into it
            if self.dry_run {
                println!(
                    "  {} Would merge {} into {}",
                    "[dry-run]".yellow(),
                    info.branch_name,
                    prep_branch
                );
                return Ok(());
            }

            // Fetch and checkout prep branch
            if !local_exists && remote_exists {
                // Branch only exists on remote - fetch it
                ctx.git.fetch_branch(&prep_branch)?;
            }
            ctx.git.checkout(&prep_branch)?;

            // Merge release branch into prep (regular merge, not squash)
            let merge_msg = format!("merge: {} into {}", info.branch_name, prep_branch);
            if let Err(merge_error) = ctx.git.merge(&info.branch_name, &merge_msg) {
                let conflicts = ctx.git.conflicted_paths()?;
                if conflicts.is_empty() {
                    // Git refused to start the merge, so there is nothing to abort.
                    return Err(merge_error);
                }
                ctx.git.merge_abort()?;
                bail!(
                    "Merging {release} into {prep_branch} conflicts in:\n  {files}\n\
                     The release branch changed lines that were also edited on the prep branch. \
                     Nothing was pushed. Resolve the conflicts from any checkout:\n\
                     \n  git fetch origin\
                     \n  git switch {prep_branch}\
                     \n  git pull --ff-only\
                     \n  git merge origin/{release}      # resolve the conflicts, then commit\
                     \n  git push\
                     \n\nThen re-run the failed Release Prep run to add the changelog entries \
                     for the release branch's new changesets.",
                    files = conflicts.join("\n  "),
                    release = info.branch_name,
                );
            }

            // After merge, smart-merge any new changesets into changelog
            let pending = pending_changesets(ctx, workspace, plan)?;
            let rollup = ChangelogRollup::new(ctx)?;
            for release in &plan.releases {
                let crate_info = workspace.get_crate(&release.name).unwrap();

                // Smart-merge changesets to preserve manual edits
                let crate_path = workspace_root.join(&crate_info.path);
                rollup.smart_merge(&crate_path, &release.new_version.to_string(), &*ctx.fs)?;
            }

            record_release_contents(ctx, info, manifest, pending)?;

            // Commit and push
            if git::has_uncommitted_changes(&*ctx.git)? {
                ctx.git.add_all()?;
                ctx.git.commit("chore: merge changesets after merge")?;
            }

            // Push prep branch
            ctx.git.push(self.dry_run)?;
        }

        println!("  {} Prep branch updated", "✓".green());

        Ok(())
    }
}

/// Changeset files in the released crates' changesets directories.
fn pending_changesets(
    ctx: &Context,
    workspace: &Workspace,
    plan: &ReleasePlan,
) -> Result<Vec<PathBuf>> {
    let collector = ChangelogCollector::with_context(ctx);
    let mut pending = Vec::new();
    for release in &plan.releases {
        let crate_info = workspace.get_crate(&release.name).unwrap();
        let dir = collector.changesets_dir(&crate_info.path);
        if ctx.fs.exists(&dir) {
            pending.extend(ctx.fs.read_dir(&dir)?);
        }
    }
    Ok(pending)
}

/// Update the prep branch's manifest with what the release now contains: the
/// `pending` changesets the rollup consumed, and the main commits whose change
/// the release branch carries, however they were cherry-picked.
fn record_release_contents(
    ctx: &Context,
    info: &ReleaseBranchInfo,
    fallback: &ReleaseManifest,
    pending: Vec<PathBuf>,
) -> Result<()> {
    let mut manifest = ReleaseManifest::read(ctx)?.unwrap_or_else(|| fallback.clone());

    let root = ctx.workspace_root();
    manifest.record_consumed(
        pending
            .into_iter()
            .filter(|path| !ctx.fs.exists(path))
            .filter_map(|path| {
                path.strip_prefix(root)
                    .ok()
                    .map(|relative| relative.to_string_lossy().into_owned())
            }),
    );

    let trunk = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?
        .branches
        .trunk;
    let parser = CommitParser::new();
    let picks = ctx
        .git
        .equivalent_commits(&info.branch_name, &format!("origin/{trunk}"))?
        .into_iter()
        .map(|source_sha| {
            let subject = ctx.git.log_commit_subject(&source_sha)?;
            let source_pr = parser
                .parse_with_files(&source_sha, &subject, Vec::new())
                .ok()
                .and_then(|commit| commit.pr_number);
            Ok(Pick {
                source_sha,
                source_pr,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    manifest.record_picks(picks);

    manifest.write(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, GitOps, PrState};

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

    fn full_test_context(
        git: FakeGitOps,
        github: FakeGithubOps,
        fs: FakeFileOps,
        metadata: FakeMetadataOps,
    ) -> Context {
        Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            github,
            fs,
            metadata,
            FakeSemverOps::new(),
        )
    }

    /// Minimal workspace files needed by the new-branch path.
    ///
    /// The workspace root in tests is `/test/workspace`.
    fn workspace_files() -> FakeFileOps {
        FakeFileOps::with_files([
            (
                "/test/workspace/.build-tools/config.toml",
                "version = 1\n[strategy]\npublish = \"crates-io\"\n",
            ),
            ("/test/workspace/Cargo.toml", "[workspace]\n"),
            (
                "/test/workspace/crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"0.9.0\"\n",
            ),
        ])
    }

    fn single_crate_metadata() -> FakeMetadataOps {
        FakeMetadataOps::new()
            .with_crate(CrateMeta::library("my-crate", "crates/my-crate").with_version("0.9.0"))
    }

    const RELEASE_BRANCH: &str = "release/my-crate@1.0.0";
    const PREP_BRANCH: &str = "release/my-crate@1.0.0-prep";

    #[test]
    fn test_prep_invalid_releases_format() {
        let git = FakeGitOps::new();
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = PrepCmd {
            releases: Some("invalid-format".to_string()),
            dry_run: false,
            create_pr: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("expected crate@version")
        );
    }

    #[test]
    fn test_prep_release_already_complete() {
        let git = FakeGitOps::new().with_tags(vec!["my-crate@1.0.0"]);
        let ctx = test_context(git, FakeGithubOps::new());

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        };

        // Should succeed early since tag exists
        let result = cmd.run(&ctx);
        assert!(result.is_ok());
    }

    const SLUG_BRANCH: &str = "release/quiet-lagoon";
    const SLUG_PREP_BRANCH: &str = "release/quiet-lagoon-prep";
    const TWO_CRATE_MANIFEST: &str = r#"{"branch":"release/quiet-lagoon","primary_crate":"alpha","version":"0.2.0","releases":[{"name":"alpha","version":"0.2.0"},{"name":"beta","version":"0.2.0"}]}"#;

    fn prep_pr(state: &str, merged_at: Option<&str>) -> PrState {
        PrState {
            number: 7,
            state: state.to_string(),
            merged_at: merged_at.map(str::to_string),
        }
    }

    /// Runs `prep` on a two-crate release branch whose crates are at `version`,
    /// with the prep branch present and GitHub reporting `pr` for it, and returns
    /// the commits it made.
    fn run_two_crate_update(version: &str, pr: PrState) -> Vec<String> {
        let git = FakeGitOps::new()
            .with_current_branch(SLUG_BRANCH)
            .with_branches([SLUG_BRANCH, SLUG_PREP_BRANCH]);
        let git_ref = git.clone();
        let github = FakeGithubOps::new().with_pr_state_for_head(SLUG_PREP_BRANCH, pr);
        let fs = FakeFileOps::with_files([("/test/workspace/.release.json", TWO_CRATE_MANIFEST)]);
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("alpha", "alpha").with_version(version))
            .with_crate(CrateMeta::library("beta", "beta").with_version(version));
        let ctx = full_test_context(git, github, fs, metadata);

        let cmd = PrepCmd {
            releases: None,
            dry_run: false,
            create_pr: false,
        };
        cmd.run(&ctx).expect("update failed");
        git_ref.commits()
    }

    #[test]
    fn test_prep_stops_once_multi_crate_prep_pr_merged() {
        // A single-commit prep PR squashed under its commit title lands as
        // `release: alpha, beta v0.2.0`, never `release: alpha v0.2.0`, so only
        // the PR's state shows that it merged.
        let commits =
            run_two_crate_update("0.2.0", prep_pr("MERGED", Some("2026-10-07T00:00:00Z")));
        assert!(commits.is_empty(), "expected no commits, got: {commits:?}");
    }

    #[test]
    fn test_prep_continues_while_prep_pr_open() {
        let commits = run_two_crate_update("0.1.0", prep_pr("OPEN", None));
        assert_eq!(
            commits,
            ["merge: release/quiet-lagoon into release/quiet-lagoon-prep"]
        );
    }

    #[test]
    fn test_prep_starts_first_release_already_at_its_version() {
        // A crate's first release keeps its current version, so the release
        // branch carries the release version before any prep PR exists.
        let git = FakeGitOps::new()
            .with_current_branch(SLUG_BRANCH)
            .with_branches([SLUG_BRANCH]);
        let git_ref = git.clone();
        let fs = workspace_files();
        let fs_ref = fs.clone();
        let ctx = full_test_context(git, FakeGithubOps::new(), fs, single_crate_metadata());

        let cmd = PrepCmd {
            releases: Some("my-crate@0.9.0".to_string()),
            dry_run: false,
            create_pr: false,
        };
        cmd.run(&ctx).expect("update failed");

        assert!(
            git_ref
                .branches_snapshot()
                .contains(&SLUG_PREP_BRANCH.to_string())
        );
        assert!(
            fs_ref
                .get(std::path::Path::new("/test/workspace/.release.json"))
                .is_some()
        );
    }

    #[test]
    fn test_parse_releases_single() {
        let releases = PrepCmd::parse_releases("my-crate@1.0.0").unwrap();
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0].name, "my-crate");
        assert_eq!(releases[0].version.to_string(), "1.0.0");
    }

    #[test]
    fn test_parse_releases_multiple() {
        let releases =
            PrepCmd::parse_releases("apollo-errors@0.3.0,apollo-errors-derive@0.3.0").unwrap();
        assert_eq!(releases.len(), 2);
        assert_eq!(releases[0].name, "apollo-errors");
        assert_eq!(releases[0].version.to_string(), "0.3.0");
        assert_eq!(releases[1].name, "apollo-errors-derive");
        assert_eq!(releases[1].version.to_string(), "0.3.0");
    }

    #[test]
    fn test_prep_creates_new_prep_branch() {
        // Prep branch does not exist — command creates it and commits the version bumps.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);

        let ctx = full_test_context(
            git,
            FakeGithubOps::new(),
            workspace_files(),
            single_crate_metadata(),
        );

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_prep_stops_before_any_change_when_a_crate_depends_on_itself() {
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);
        let git_ref = git.clone();
        let metadata = FakeMetadataOps::new().with_crate(
            CrateMeta::library("my-crate", "crates/my-crate")
                .with_version("0.9.0")
                .with_self_dependency("dev-dependencies"),
        );
        let ctx = full_test_context(git, FakeGithubOps::new(), workspace_files(), metadata);

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        };

        let err = cmd.run(&ctx).unwrap_err().to_string();
        assert!(err.contains("my-crate lists itself"), "got: {err}");
        assert!(git_ref.commits().is_empty());
        assert!(
            !git_ref
                .branches_snapshot()
                .contains(&PREP_BRANCH.to_string())
        );
    }

    #[test]
    fn test_prep_merges_into_existing_prep_branch() {
        // Prep branch already exists — command merges the release branch into it.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH, PREP_BRANCH]);

        let ctx = full_test_context(
            git,
            FakeGithubOps::new(),
            FakeFileOps::new(),
            single_crate_metadata(),
        );

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        };

        let result = cmd.run(&ctx);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
    }

    #[test]
    fn test_prep_dry_run_with_new_branch() {
        // Dry run with no prep branch — returns Ok without touching files.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH]);

        let ctx = full_test_context(
            git,
            FakeGithubOps::new(),
            // No files: dry run must return before any fs access.
            FakeFileOps::new(),
            single_crate_metadata(),
        );

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: true,
            create_pr: false,
        };

        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_prep_dry_run_with_existing_branch() {
        // Dry run with prep branch present — returns Ok without performing the merge.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH, PREP_BRANCH]);

        let ctx = full_test_context(
            git,
            FakeGithubOps::new(),
            FakeFileOps::new(),
            single_crate_metadata(),
        );

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: true,
            create_pr: false,
        };

        assert!(cmd.run(&ctx).is_ok());
    }

    #[test]
    fn test_prep_merge_conflict_names_files_and_next_steps() {
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH, PREP_BRANCH])
            .with_merge_conflicts(["my-crate/src/lib.rs", "my-crate/CHANGELOG.md"]);
        let git_ref = git.clone();

        let ctx = full_test_context(
            git,
            FakeGithubOps::new(),
            FakeFileOps::new(),
            single_crate_metadata(),
        );

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: false,
        };

        let msg = cmd.run(&ctx).unwrap_err().to_string();
        assert!(
            msg.contains("conflicts in:\n  my-crate/src/lib.rs\n  my-crate/CHANGELOG.md\n"),
            "error should list the conflicting files: {msg}"
        );
        assert!(
            msg.contains(&format!("git merge origin/{RELEASE_BRANCH}")),
            "error should say how to resolve the conflict: {msg}"
        );
        assert!(
            git_ref.conflicted_paths().unwrap().is_empty(),
            "the merge should be aborted"
        );
        assert!(git_ref.commits().is_empty(), "nothing should be committed");
    }

    #[test]
    fn test_prep_with_create_pr_updates_existing_pr() {
        // When a PR already exists, update its body rather than creating a new one.
        let git = FakeGitOps::new()
            .with_current_branch(RELEASE_BRANCH)
            .with_branches([RELEASE_BRANCH, PREP_BRANCH]);
        let github = FakeGithubOps::new().with_pr_list_result(42);

        let ctx = full_test_context(git, github, FakeFileOps::new(), single_crate_metadata());

        let cmd = PrepCmd {
            releases: Some("my-crate@1.0.0".to_string()),
            dry_run: false,
            create_pr: true,
        };

        assert!(cmd.run(&ctx).is_ok());
    }
}
