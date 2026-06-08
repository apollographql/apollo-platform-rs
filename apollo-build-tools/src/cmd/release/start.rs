//! Start a release
//!
//! Creates the main release branch and pushes it to origin. CI will then
//! automatically create the RC and final branches and open the PR.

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

/// Information parsed from a release branch name
#[derive(Debug, Clone)]
pub(crate) struct ReleaseBranchInfo {
    /// The full branch name (e.g., "release/apollo-errors@0.2.0")
    pub branch_name: String,
    /// Primary crate name (e.g., "apollo-errors")
    pub primary_crate: String,
    /// Target version (e.g., "0.2.0")
    pub version: Version,
}

impl ReleaseBranchInfo {
    /// Parse a release branch name into its components
    pub(crate) fn parse(branch_name: &str) -> Option<Self> {
        // Match release/{crate}@{version} (base release branch, no -rc or -final suffix)
        let re = Regex::new(r"^release/(.+)@(\d+\.\d+\.\d+)$").ok()?;
        let caps = re.captures(branch_name)?;

        let primary_crate = caps.get(1)?.as_str().to_string();
        let version_str = caps.get(2)?.as_str();
        let version = Version::parse(version_str).ok()?;

        Some(Self {
            branch_name: branch_name.to_string(),
            primary_crate,
            version,
        })
    }

    /// Parse a branch name that may carry a `-rc` or `-final` suffix.
    ///
    /// Accepts `release/crate@version`, `release/crate@version-rc`, and
    /// `release/crate@version-final`. Returns `None` if the stripped name
    /// does not match the expected format.
    pub(crate) fn from_any_branch(branch: &str) -> Option<Self> {
        let base = branch
            .strip_suffix("-final")
            .or_else(|| branch.strip_suffix("-rc"))
            .unwrap_or(branch);
        Self::parse(base)
    }

    /// Get the RC branch name (single ephemeral branch, reset on each push)
    pub(crate) fn rc_branch_name(&self) -> String {
        format!("{}-rc", self.branch_name)
    }

    /// Get the final branch name
    pub(crate) fn final_branch_name(&self) -> String {
        format!("{}-final", self.branch_name)
    }

    /// Find the next RC number by scanning existing RC tags
    pub(crate) fn next_rc_number(&self, git: &dyn GitOps) -> Result<u32> {
        // Tags are created by tag_name(), which produces "{crate}@{version}".
        // RC tags look like: apollo-errors@0.2.0-rc.1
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

        // Check if release branch already exists
        let release_branch = plan.branch_name();
        if ctx.git.remote_branch_exists(&release_branch)? {
            outro_cancel(format!(
                "Release branch '{}' already exists",
                release_branch
            ))
            .into_diagnostic()?;
            return Ok(());
        }

        // Parse release info for display
        let info = ReleaseBranchInfo::parse(&release_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", release_branch))?;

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

        // Build releases list with crate@version pairs, primary crate first
        // The workflow uses the first entry to name the release branch
        let releases_list: Vec<String> = std::iter::once(&plan.primary_crate)
            .chain(
                plan.releases
                    .iter()
                    .map(|r| &r.name)
                    .filter(|n| *n != &plan.primary_crate),
            )
            .filter_map(|name| {
                plan.releases
                    .iter()
                    .find(|r| &r.name == name)
                    .map(|r| format!("{}@{}", r.name, r.new_version))
            })
            .collect();
        let releases_str = releases_list.join(",");

        // Trigger workflow
        if self.dry_run {
            log::warning(format!(
                "[dry-run] Would trigger workflow:\n   Branch: {}\n   Source: {}\n   Releases: {}",
                release_branch, self.git_ref, releases_str
            ))
            .into_diagnostic()?;
        } else {
            let sp = spinner();
            sp.start("Triggering workflow...");
            ctx.github.workflow_run(
                "release-branch-update.yml",
                &[("releases", &releases_str), ("ref", &self.git_ref)],
            )?;
            sp.stop("Workflow triggered");
        }

        // Show next steps
        log::step(format!("Branch: {}", release_branch)).into_diagnostic()?;
        log::step(format!("Final:  {}", info.final_branch_name())).into_diagnostic()?;

        let next_steps = format!(
            "Next steps:\n\
             │\n\
             │  1. Wait for CI to create branches and PR\n\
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

        // Check if release branch already exists
        let release_branch = plan.branch_name();
        if ctx.git.remote_branch_exists(&release_branch)? {
            bail!("Release branch '{}' already exists.", release_branch);
        }

        // Build releases list with crate@version pairs, primary crate first
        // The workflow uses the first entry to name the release branch
        let releases_list: Vec<String> = std::iter::once(&plan.primary_crate)
            .chain(
                plan.releases
                    .iter()
                    .map(|r| &r.name)
                    .filter(|n| *n != &plan.primary_crate),
            )
            .filter_map(|name| {
                plan.releases
                    .iter()
                    .find(|r| &r.name == name)
                    .map(|r| format!("{}@{}", r.name, r.new_version))
            })
            .collect();
        let releases_str = releases_list.join(",");

        if self.dry_run {
            println!("[dry-run] Would trigger workflow:");
            println!("  Branch: {}", release_branch);
            println!("  Source: {}", self.git_ref);
            println!("  Releases: {}", releases_str);
        } else {
            ctx.github.workflow_run(
                "release-branch-update.yml",
                &[("releases", &releases_str), ("ref", &self.git_ref)],
            )?;
            println!("Workflow triggered for {}", release_branch);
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

        println!("   Branch: {}", plan.branch_name());
        println!();
    }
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
    use crate::services::fake::FakeGitOps;

    #[test]
    fn test_release_branch_info_parse_valid() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(info.branch_name, "release/apollo-errors@0.2.0");
        assert_eq!(info.primary_crate, "apollo-errors");
        assert_eq!(info.version, Version::new(0, 2, 0));
    }

    #[test]
    fn test_release_branch_info_parse_with_dashes() {
        let info = ReleaseBranchInfo::parse("release/my-cool-crate@1.0.0").unwrap();
        assert_eq!(info.primary_crate, "my-cool-crate");
    }

    #[test]
    fn test_release_branch_info_parse_invalid_no_version() {
        assert!(ReleaseBranchInfo::parse("release/apollo-errors").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_rc_suffix() {
        // RC branches shouldn't match the base pattern
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@0.2.0-rc").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_final_suffix() {
        // Final branches shouldn't match the base pattern
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@0.2.0-final").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_prefix() {
        assert!(ReleaseBranchInfo::parse("feature/apollo-errors@0.2.0").is_none());
    }

    #[test]
    fn test_release_branch_info_parse_invalid_version() {
        assert!(ReleaseBranchInfo::parse("release/apollo-errors@invalid").is_none());
    }

    #[test]
    fn test_rc_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(info.rc_branch_name(), "release/apollo-errors@0.2.0-rc");
    }

    #[test]
    fn test_final_branch_name() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        assert_eq!(
            info.final_branch_name(),
            "release/apollo-errors@0.2.0-final"
        );
    }

    #[test]
    fn test_next_rc_number_no_existing_tags() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new();

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 1);
    }

    #[test]
    fn test_next_rc_number_with_existing_tags() {
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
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
        let info = ReleaseBranchInfo::parse("release/apollo-errors@0.2.0").unwrap();
        let git = FakeGitOps::new().with_tags(vec![
            "apollo-errors@0.2.0-rc.1".to_string(),
            "other-crate@0.2.0-rc.5".to_string(),  // different crate
            "apollo-errors@0.3.0-rc.10".to_string(), // different version
        ]);

        let rc_num = info.next_rc_number(&git).unwrap();
        assert_eq!(rc_num, 2);
    }

    #[test]
    fn test_from_any_branch_base_branch() {
        let info = ReleaseBranchInfo::from_any_branch("release/my-crate@1.0.0").unwrap();
        assert_eq!(info.primary_crate, "my-crate");
        assert_eq!(info.version.to_string(), "1.0.0");
    }

    #[test]
    fn test_from_any_branch_rc_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/my-crate@1.0.0-rc").unwrap();
        assert_eq!(info.primary_crate, "my-crate");
        assert_eq!(info.version.to_string(), "1.0.0");
    }

    #[test]
    fn test_from_any_branch_final_suffix() {
        let info = ReleaseBranchInfo::from_any_branch("release/my-crate@1.0.0-final").unwrap();
        assert_eq!(info.primary_crate, "my-crate");
        assert_eq!(info.version.to_string(), "1.0.0");
    }

    #[test]
    fn test_from_any_branch_invalid() {
        assert!(ReleaseBranchInfo::from_any_branch("not-a-release-branch").is_none());
    }

}
