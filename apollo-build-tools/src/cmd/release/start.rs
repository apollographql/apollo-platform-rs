//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the final branch and open the PR.

use crate::cmd::release::manifest::ReleaseManifest;
use crate::cmd::release::names;
use crate::commits::BumpLevel;
use crate::release_plan::{
    create_release_plan, create_release_plan_with_additions, expand_plan_for_version_override,
};
use crate::services::{Context, GitOps};
use crate::support::interactive;
use crate::version::bump_version;
use crate::workspace::Workspace;
use clap::Args;
use miette::{IntoDiagnostic, Result, bail};
use regex::Regex;
use semver::Version;
use std::collections::{HashSet, VecDeque};
use std::io::IsTerminal;

/// Information about a release branch.
#[derive(Debug, Clone)]
pub(crate) struct ReleaseBranchInfo {
    /// The full branch name (e.g., `release/jolly-farmer`)
    pub branch_name: String,
    /// Primary crate name — populated from the manifest.
    pub primary_crate: String,
    /// Target version — populated from the manifest.
    pub version: Version,
}

impl ReleaseBranchInfo {
    /// Validate a release branch name and return a `ReleaseBranchInfo`.
    ///
    /// Accepts `release/{slug}` where `{slug}` does not end with `-rc` or
    /// `-final`. `primary_crate` and `version` are not populated; use
    /// [`from_manifest`](Self::from_manifest) when you need crate metadata.
    pub(crate) fn parse(branch_name: &str) -> Option<Self> {
        let slug = branch_name.strip_prefix("release/")?;
        if slug.is_empty() || slug.ends_with("-rc") || slug.ends_with("-final") {
            return None;
        }
        Some(Self {
            branch_name: branch_name.to_string(),
            primary_crate: String::new(),
            version: Version::new(0, 0, 0),
        })
    }

    /// Build a `ReleaseBranchInfo` from a manifest.
    ///
    /// Strips a `-rc` or `-final` suffix from `branch` before validating.
    pub(crate) fn from_manifest(branch: &str, manifest: &ReleaseManifest) -> Result<Self> {
        let base = Self::strip_rc_final(branch);
        Self::parse(base)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", branch))?;
        let version = Version::parse(&manifest.version)
            .map_err(|e| miette::miette!("Invalid version in manifest: {e}"))?;
        Ok(Self {
            branch_name: base.to_string(),
            primary_crate: manifest.primary_crate.clone(),
            version,
        })
    }

    fn strip_rc_final(branch: &str) -> &str {
        branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(branch)
    }

    /// Like [`parse`](Self::parse), but also accepts branches with a `-rc` or
    /// `-final` suffix, stripping it before validation.
    pub(crate) fn from_any_branch(branch: &str) -> Option<Self> {
        Self::parse(Self::strip_rc_final(branch))
    }

    /// Get the RC branch name
    pub(crate) fn rc_branch_name(&self) -> String {
        format!("{}-rc", self.branch_name)
    }

    /// Get the final branch name
    pub(crate) fn final_branch_name(&self) -> String {
        format!("{}-final", self.branch_name)
    }

    /// Find the next RC number by scanning existing RC tags
    pub(crate) fn next_rc_number(&self, git: &dyn GitOps) -> Result<u32> {
        let pattern = format!("{}@{}-rc.*", self.primary_crate, self.version);
        let tags = git.tags(&pattern)?;

        let mut max_rc = 0u32;
        let rc_re = Regex::new(&format!(
            r"^{}@{}-rc\.(\d+)$",
            regex::escape(&self.primary_crate),
            regex::escape(&self.version.to_string())
        ))
        .map_err(|e| miette::miette!("Invalid regex: {}", e))?;

        for tag in tags {
            if let Some(caps) = rc_re.captures(&tag)
                && let Some(num) = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok())
            {
                max_rc = max_rc.max(num);
            }
        }

        Ok(max_rc + 1)
    }
}

/// Start a release
///
/// This creates the main release branch and pushes it to origin.
/// CI will automatically create the RC and final branches and open the PR.
#[derive(Args)]
pub(crate) struct StartCmd {
    /// Primary crate to release (interactive selection if not specified)
    #[arg(value_name = "CRATE")]
    pub crate_name: Option<String>,

    /// Specific version to release (calculated from commits if not specified)
    #[arg(long)]
    pub version: Option<String>,

    /// Git ref to create the release from (default: main)
    #[arg(long, value_name = "REF", default_value = "main")]
    pub git_ref: String,

    /// Dry-run mode: create local branch but skip push
    #[arg(long)]
    pub dry_run: bool,

    /// Force release even if there are no changes since the last release
    #[arg(long)]
    pub force: bool,
}

impl StartCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        // Use interactive UI only if running in a terminal
        if std::io::stdin().is_terminal() {
            self.run_interactive(ctx)
        } else {
            self.run_non_interactive(ctx)
        }
    }

    /// Interactive release flow with beautiful CLI UI
    fn run_interactive(&self, ctx: &Context) -> Result<()> {
        use cliclack::{intro, log, multiselect, outro, outro_cancel, spinner};

        let workspace_root = ctx.workspace_root();

        // Get crate name (from arg or interactive selection)
        let crate_name = match &self.crate_name {
            Some(name) => name.clone(),
            None => match interactive::select_crate(workspace_root, &*ctx.fs)? {
                Some(name) => name,
                None => bail!("No crate specified. Usage: release start <CRATE>"),
            },
        };

        // Show intro banner
        intro(format!("Release: {}", crate_name)).into_diagnostic()?;

        if self.dry_run {
            log::warning("[dry-run] No changes will be made").into_diagnostic()?;
        }

        // Fetch latest from origin with spinner
        let sp = spinner();
        sp.start("Fetching latest from origin...");
        ctx.git.fetch()?;
        sp.stop("Fetched latest refs");

        // Load workspace with spinner
        let sp = spinner();
        sp.start("Loading workspace...");
        let workspace = Workspace::load_from_metadata(ctx)?;
        let crate_count = workspace.crates.len();
        sp.stop(format!("Found {} crates", crate_count));

        // Check for related crates (e.g., derive macros) with changes
        let related = interactive::find_related_crates_with_changes(&workspace, &crate_name);

        // Multi-select for related crates (if any)
        let additional: Vec<String> = if related.is_empty() {
            vec![]
        } else {
            let mut ms = multiselect(format!(
                "Include related crates? ({} found with changes)",
                related.len()
            ));

            // Collect names for initial values
            let initial: Vec<String> = related.iter().map(|rc| rc.name.clone()).collect();

            for rc in &related {
                let commit_summary = if rc.commits.len() == 1 {
                    format!("1 commit: {}", rc.commits[0])
                } else {
                    format!("{} commits", rc.commits.len())
                };
                ms = ms.item(rc.name.clone(), &rc.name, commit_summary);
            }

            ms.initial_values(initial)
                .required(false)
                .interact()
                .into_diagnostic()?
        };

        // Create release plan with any additional crates the user confirmed
        let sp = spinner();
        sp.start("Analyzing changes...");
        let plan = if additional.is_empty() {
            create_release_plan(&workspace, &crate_name)?
        } else {
            create_release_plan_with_additions(&workspace, &crate_name, &additional)?
        };

        // Validate that the crate has changes (unless --force is used)
        if !plan.primary_has_changes {
            sp.stop("No changes found");
            if self.force {
                log::warning(format!(
                    "Crate '{}' has no changes since last release ({}), but --force was specified",
                    crate_name,
                    plan.primary_last_tag.as_ref().unwrap()
                ))
                .into_diagnostic()?;
            } else {
                outro_cancel(format!(
                    "Crate '{}' has no changes since last release ({}). Use --force to release anyway.",
                    crate_name,
                    plan.primary_last_tag.as_ref().unwrap()
                ))
                .into_diagnostic()?;
                return Ok(());
            }
        }

        let commit_count: usize = plan
            .releases
            .iter()
            .map(|r| {
                workspace
                    .get_crate(&r.name)
                    .map(|c| c.commits_since_tag.len())
                    .unwrap_or(0)
            })
            .sum();
        sp.stop(format!(
            "Found {} commits across {} crates",
            commit_count,
            plan.releases.len()
        ));

        // Show commits for each crate
        for release in &plan.releases {
            if let Some(crate_info) = workspace.get_crate(&release.name) {
                let commits: Vec<_> = crate_info
                    .commits_since_tag
                    .iter()
                    .filter(|c| c.bump_type > BumpLevel::None)
                    .collect();
                if !commits.is_empty() {
                    println!();
                    println!("   {}:", release.name);
                    for commit in commits {
                        println!("      • {}", commit.message);
                    }
                }
            }
        }
        println!();

        // Check for unpublished dependencies (blocking issue)
        if plan.has_unpublished_deps() {
            log::error("Cannot proceed: unpublished dependencies detected").into_diagnostic()?;
            println!();
            for dep in &plan.unpublished_deps {
                println!(
                    "   {} depends on {} (never published)",
                    dep.crate_name, dep.dependency
                );
            }
            println!();
            let unique_deps: std::collections::HashSet<_> = plan
                .unpublished_deps
                .iter()
                .map(|d| &d.dependency)
                .collect();
            let dep_list: Vec<_> = unique_deps.into_iter().collect();
            outro_cancel(format!(
                "Release the following crate(s) first: {}",
                dep_list.into_iter().cloned().collect::<Vec<_>>().join(", ")
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        let mut plan = plan;

        // Override version if specified
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            plan.override_primary_version(version);
        }

        // Prompt for version bump for each crate (only if not already specified via CLI)
        if self.version.is_none() {
            // Use a dynamic queue to handle cascades from version overrides
            let mut pending: VecDeque<String> =
                plan.releases.iter().map(|r| r.name.clone()).collect();
            let mut processed: HashSet<String> = HashSet::new();

            while let Some(crate_name) = pending.pop_front() {
                if processed.contains(&crate_name) {
                    continue;
                }
                processed.insert(crate_name.clone());

                let release = plan
                    .releases
                    .iter()
                    .find(|r| r.name == crate_name)
                    .expect("crate should be in releases");
                let suggested_bump = release.actual_bump();
                let current_version = release.current_version.clone();
                let is_primary = crate_name == plan.primary_crate;

                // Build options with version previews
                // Use Option<BumpLevel> to allow Skip (None) for non-primary crates
                let prompt = if is_primary {
                    format!("{} (primary)", crate_name)
                } else {
                    crate_name.clone()
                };

                let is_first_release = matches!(
                    release.reason,
                    crate::release_plan::ReleaseReason::FirstRelease { .. }
                );

                let mut selector = cliclack::select(prompt);

                // For first releases of non-primary crates, show Skip first as the default
                if !is_primary && is_first_release {
                    selector = selector.item(None, "Skip", "Don't release this crate");
                }

                for level in [BumpLevel::Patch, BumpLevel::Minor, BumpLevel::Major] {
                    let new_ver = bump_version(&current_version, level);
                    let label = match level {
                        BumpLevel::Major => "Major",
                        BumpLevel::Minor => "Minor",
                        BumpLevel::Patch => "Patch",
                        BumpLevel::None => "None",
                    };
                    let hint = format!("{} → {}", current_version, new_ver);
                    selector = selector.item(Some(level), label, hint);
                }

                // Add Skip option at the end for non-primary crates that have been released before
                if !is_primary && !is_first_release {
                    selector = selector.item(None, "Skip", "Don't release this crate");
                }

                // Default to Skip for first releases, otherwise use suggested bump
                let default_value = if !is_primary && is_first_release {
                    None
                } else {
                    Some(suggested_bump)
                };

                let selected: Option<BumpLevel> = selector
                    .initial_value(default_value)
                    .interact()
                    .into_diagnostic()?;

                // Handle Skip selection
                let Some(selected_bump) = selected else {
                    // Remove from release plan
                    plan.releases.retain(|r| r.name != crate_name);
                    log::info(format!("Skipped {} (removed from release)", crate_name))
                        .into_diagnostic()?;
                    continue;
                };

                // Apply version and check for cascade expansion
                // expand_plan_for_version_override updates the version and adds dependents if needed
                let new_version = bump_version(&current_version, selected_bump);
                let new_crates = expand_plan_for_version_override(
                    &workspace,
                    &mut plan,
                    &crate_name,
                    new_version,
                )?;

                // Show feedback for newly expanded crates
                if !new_crates.is_empty() {
                    show_cascade_feedback(&plan, &new_crates)?;

                    // Add newly cascaded crates to the pending queue
                    for name in new_crates {
                        pending.push_back(name);
                    }
                }

                // For primary crate: show remaining crates in release plan
                // This helps the user understand what's included and why
                if is_primary && plan.releases.len() > 1 {
                    let remaining: Vec<_> = plan
                        .releases
                        .iter()
                        .filter(|r| r.name != plan.primary_crate)
                        .collect();

                    if !remaining.is_empty() {
                        println!();
                        log::remark(format!(
                            "Release includes {} additional crate(s):",
                            remaining.len()
                        ))
                        .into_diagnostic()?;

                        for release in &remaining {
                            let reason_str = match &release.reason {
                                crate::release_plan::ReleaseReason::HasChanges { commits } => {
                                    if commits.is_empty() {
                                        "has changes".to_string()
                                    } else {
                                        format!("{} commit(s)", commits.len())
                                    }
                                }
                                crate::release_plan::ReleaseReason::FirstRelease { .. } => {
                                    "first release".to_string()
                                }
                                crate::release_plan::ReleaseReason::UnpinnedDependency {
                                    dependency,
                                } => {
                                    format!("unpinned dep: {}", dependency)
                                }
                                crate::release_plan::ReleaseReason::Pre1MinorDependency {
                                    dependency,
                                } => {
                                    format!("pre-1.0 cascade: {}", dependency)
                                }
                            };
                            println!(
                                "   • {} {} → {} ({})",
                                release.name,
                                release.current_version,
                                release.new_version,
                                reason_str
                            );
                        }
                        println!();
                    }
                }
            }
        }

        // Display final release plan
        log::info("Final Release Plan").into_diagnostic()?;
        self.print_plan_table(&plan);

        // Confirm before triggering
        let proceed = if self.dry_run {
            true // Skip confirmation in dry-run
        } else {
            cliclack::confirm("Proceed with release?")
                .initial_value(true)
                .interact()
                .into_diagnostic()?
        };

        if !proceed {
            outro_cancel("Release cancelled").into_diagnostic()?;
            return Ok(());
        }

        // Pick a unique branch name
        let release_branch = generate_unique_branch_name(ctx)?;
        let info = ReleaseBranchInfo::parse(&release_branch)
            .ok_or_else(|| miette::miette!("Generated invalid branch name: {}", release_branch))?;

        // Determine the primary version
        let primary_version = plan
            .releases
            .iter()
            .find(|r| r.name == plan.primary_crate)
            .map(|r| r.new_version.to_string())
            .ok_or_else(|| miette::miette!("Primary crate not found in release plan"))?;

        if self.dry_run {
            log::warning(format!(
                "[dry-run] Would create branch '{}' from '{}' and push",
                release_branch, self.git_ref
            ))
            .into_diagnostic()?;
        } else {
            let sp = spinner();
            sp.start(format!("Creating release branch {}...", release_branch));
            ctx.git.checkout(&self.git_ref)?;
            ctx.git.create_branch(&release_branch)?;
            let manifest = ReleaseManifest::from_plan(
                &release_branch,
                &plan.primary_crate,
                &primary_version,
                &plan,
            );
            manifest.write(ctx)?;
            ctx.git.add_all()?;
            ctx.git.commit("chore: add release manifest")?;
            ctx.git.push(false)?;
            sp.stop(format!("Branch {} created and pushed", release_branch));
        }

        // Show next steps
        log::step(format!("Branch: {}", release_branch)).into_diagnostic()?;
        log::step(format!("Final:  {}", info.final_branch_name())).into_diagnostic()?;

        let next_steps = format!(
            "Next steps:\n\
             │\n\
             │  1. Wait for CI to create the final branch and PR\n\
             │  2. Review and approve the PR\n\
             │  3. Cherry-pick fixes if needed: git cherry-pick <commit> && git push\n\
             │  4. Create RC: apollo-build-tools release rc {}\n\
             │  5. Merge PR when ready to publish",
            release_branch
        );

        outro(next_steps).into_diagnostic()?;

        Ok(())
    }

    /// Non-interactive release flow for CI/scripts
    fn run_non_interactive(&self, ctx: &Context) -> Result<()> {
        let crate_name = self
            .crate_name
            .as_ref()
            .ok_or_else(|| miette::miette!("Crate name required in non-interactive mode"))?;

        // Fetch latest from origin
        ctx.git.fetch()?;

        // Load workspace
        let workspace = Workspace::load_from_metadata(ctx)?;

        // Create release plan (no interactive prompts for related crates)
        let plan = create_release_plan(&workspace, crate_name)?;

        // Validate that the crate has changes (unless --force is used)
        if !plan.primary_has_changes && !self.force {
            bail!(
                "Crate '{}' has no changes since last release ({}). Use --force to release anyway.",
                crate_name,
                plan.primary_last_tag.as_ref().unwrap()
            );
        }

        // Check for unpublished dependencies (blocking issue)
        if plan.has_unpublished_deps() {
            let unique_deps: std::collections::HashSet<_> = plan
                .unpublished_deps
                .iter()
                .map(|d| &d.dependency)
                .collect();
            let dep_list: Vec<_> = unique_deps.into_iter().cloned().collect();
            bail!(
                "Cannot proceed: {} depends on unpublished crate(s): {}. Release them first.",
                crate_name,
                dep_list.join(", ")
            );
        }

        let mut plan = plan;

        // Override version if specified
        if let Some(version_str) = &self.version {
            let version = Version::parse(version_str)
                .map_err(|e| miette::miette!("Invalid version '{}': {}", version_str, e))?;
            plan.override_primary_version(version);
        }

        // Pick a unique branch name
        let release_branch = generate_unique_branch_name(ctx)?;

        // Determine the primary version
        let primary_version = plan
            .releases
            .iter()
            .find(|r| r.name == plan.primary_crate)
            .map(|r| r.new_version.to_string())
            .ok_or_else(|| miette::miette!("Primary crate not found in release plan"))?;

        if self.dry_run {
            println!("[dry-run] Would create branch: {}", release_branch);
            println!("  Source: {}", self.git_ref);
        } else {
            ctx.git.checkout(&self.git_ref)?;
            ctx.git.create_branch(&release_branch)?;
            let manifest = ReleaseManifest::from_plan(
                &release_branch,
                &plan.primary_crate,
                &primary_version,
                &plan,
            );
            manifest.write(ctx)?;
            ctx.git.add_all()?;
            ctx.git.commit("chore: add release manifest")?;
            ctx.git.push(false)?;
            println!("Release branch created: {}", release_branch);
        }

        Ok(())
    }

    /// Print release plan as a formatted table with commits
    fn print_plan_table(&self, plan: &crate::release_plan::ReleasePlan) {
        use crate::release_plan::ReleaseReason;

        println!();

        for release in &plan.releases {
            let bump_str = match release.actual_bump() {
                BumpLevel::Major => "major",
                BumpLevel::Minor => "minor",
                BumpLevel::Patch => "patch",
                BumpLevel::None => "none",
            };
            let is_primary = release.name == plan.primary_crate;
            let marker = if is_primary { " ◀" } else { "" };

            // Crate header with version info
            println!(
                "   {} {} → {} ({}){}",
                release.name, release.current_version, release.new_version, bump_str, marker
            );

            // Show commits or reason
            match &release.reason {
                ReleaseReason::HasChanges { commits } | ReleaseReason::FirstRelease { commits } => {
                    if commits.is_empty() {
                        println!("      • initial release");
                    } else {
                        for commit in commits {
                            println!("      • {}", commit.message);
                        }
                    }
                }
                ReleaseReason::UnpinnedDependency { dependency } => {
                    println!("      • dependency update: {}", dependency);
                }
                ReleaseReason::Pre1MinorDependency { dependency } => {
                    println!("      • pre-1.0 minor bump: {}", dependency);
                }
            }
            println!();
        }

        println!();
    }
}

/// Generate a unique release branch name that doesn't yet exist on the remote.
fn generate_unique_branch_name(ctx: &Context) -> Result<String> {
    for _ in 0..20 {
        let name = names::generate();
        if !ctx.git.remote_branch_exists(&name)? {
            return Ok(name);
        }
    }
    bail!("Could not generate a unique release branch name after 20 attempts");
}

/// Show feedback about crates added due to pre-1.0 minor cascade
fn show_cascade_feedback(
    plan: &crate::release_plan::ReleasePlan,
    crate_names: &[String],
) -> Result<()> {
    use cliclack::log;

    println!();
    log::remark(format!(
        "Pre-1.0 minor bump cascades to {} additional crate(s):",
        crate_names.len()
    ))
    .into_diagnostic()?;

    for name in crate_names {
        if let Some(release) = plan.releases.iter().find(|r| &r.name == name) {
            let trigger = match &release.reason {
                crate::release_plan::ReleaseReason::Pre1MinorDependency { dependency } => {
                    dependency.as_str()
                }
                _ => "unknown",
            };
            println!(
                "   • {} {} → {} (via {})",
                name, release.current_version, release.new_version, trigger
            );
        } else {
            println!("   • {}", name);
        }
    }
    println!();

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::release::manifest::ManifestEntry;
    use crate::services::fake::FakeGitOps;

    fn test_manifest(primary_crate: &str, version: &str) -> ReleaseManifest {
        ReleaseManifest {
            branch: format!("release/jolly-{primary_crate}"),
            primary_crate: primary_crate.to_string(),
            version: version.to_string(),
            releases: vec![ManifestEntry {
                name: primary_crate.to_string(),
                version: version.to_string(),
            }],
        }
    }

    #[test]
    fn test_release_branch_info_parse_random_format() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_release_branch_info_parse_with_dashes() {
        let info = ReleaseBranchInfo::parse("release/my-cool-branch").unwrap();
        assert_eq!(info.branch_name, "release/my-cool-branch");
    }

    #[test]
    fn test_release_branch_info_parse_invalid_rc_suffix() {
        assert!(ReleaseBranchInfo::parse("release/jolly-farmer-rc").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_final_suffix() {
        assert!(ReleaseBranchInfo::parse("release/jolly-farmer-final").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_prefix() {
        assert!(ReleaseBranchInfo::parse("feature/jolly-farmer").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_empty_slug() {
        assert!(ReleaseBranchInfo::parse("release/").is_none());
    }

    #[test]
    fn test_rc_branch_name() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.rc_branch_name(), "release/jolly-farmer-rc");
    }

    #[test]
    fn test_final_branch_name() {
        let info = ReleaseBranchInfo::parse("release/jolly-farmer").unwrap();
        assert_eq!(info.final_branch_name(), "release/jolly-farmer-final");
    }

    #[test]
    fn test_from_manifest() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info = ReleaseBranchInfo::from_manifest("release/jolly-farmer", &manifest).unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, Version::new(0, 2, 0));
    }

    #[test]
    fn test_from_manifest_strips_rc_suffix() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info = ReleaseBranchInfo::from_manifest("release/jolly-farmer-rc", &manifest).unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_manifest_strips_final_suffix() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info =
            ReleaseBranchInfo::from_manifest("release/jolly-farmer-final", &manifest).unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_next_rc_number_no_existing_tags() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info = ReleaseBranchInfo::from_manifest("release/jolly-farmer", &manifest).unwrap();
        let git = FakeGitOps::new();

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 1);
    }

    #[test]
    fn test_next_rc_number_with_existing_tags() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info = ReleaseBranchInfo::from_manifest("release/jolly-farmer", &manifest).unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0-rc.1".to_string(),
            "apollo-errors@0.2.0-rc.2".to_string(),
            "apollo-errors@0.2.0-rc.3".to_string(),
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 4);
    }

    #[test]
    fn test_next_rc_number_ignores_other_crate_tags() {
        let manifest = test_manifest("apollo-errors", "0.2.0");
        let info = ReleaseBranchInfo::from_manifest("release/jolly-farmer", &manifest).unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0-rc.1".to_string(),
            "other-crate@0.2.0-rc.5".to_string(),
            "apollo-errors@0.3.0-rc.10".to_string(),
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 2);
    }

    #[test]
    fn test_from_any_branch_base_branch() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_rc_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer-rc").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_final_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/jolly-farmer-final").unwrap();
        assert_eq!(info.branch_name, "release/jolly-farmer");
    }

    #[test]
    fn test_from_any_branch_invalid() {
        assert!(ReleaseBranchInfo::from_any_branch("not-a-release-branch").is_none());
    }
}
