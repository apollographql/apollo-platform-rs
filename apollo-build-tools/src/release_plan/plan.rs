//! Release planning algorithm
//!
//! This module implements the core algorithm for determining which crates
//! need to be released together based on the pinned dependency model.

use super::types::{
    CrateRelease, DependencyPin, ReleasePlan, ReleaseReason, RepinAction, StaleDependency,
    UnpublishedDependency,
};
use crate::commits::BumpLevel;
use crate::version::bump_version;
use crate::workspace::Workspace;
use miette::{Result, bail};
use semver::Version;
use std::collections::{HashMap, HashSet};

/// Create a release plan for the given crate
///
/// The algorithm:
/// 1. Start with the primary crate (and any additional crates specified)
/// 2. Include any unpinned dependencies (transitively)
/// 3. Sort in topological order (dependencies before dependents)
/// 4. Calculate version bumps for each crate
/// 5. Identify dependents that need re-pinning (but won't be released)
///
/// The returned plan includes `primary_has_changes` which callers can check
/// to decide whether to proceed or fail.
///
/// Use `additional_crates` to include extra crates in the release (e.g., when
/// the user confirms including a derive macro crate interactively).
pub(crate) fn create_release_plan(
    workspace: &Workspace,
    primary_crate: &str,
) -> Result<ReleasePlan> {
    create_release_plan_with_additions(workspace, primary_crate, &[])
}

/// Create a release plan with additional crates to include
///
/// Same as `create_release_plan`, but also includes the specified additional
/// crates (e.g., derive macros that the user confirmed to release together).
pub(crate) fn create_release_plan_with_additions(
    workspace: &Workspace,
    primary_crate: &str,
    additional_crates: &[String],
) -> Result<ReleasePlan> {
    // Verify the crate exists
    let primary_info = workspace
        .get_crate(primary_crate)
        .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", primary_crate))?;

    let primary_has_changes = primary_info.has_changes() || primary_info.last_tag.is_none();
    let primary_last_tag = primary_info.last_tag.clone();

    // Build the release set
    let mut release_set = build_release_set(workspace, primary_crate, additional_crates)?;

    // Expand release set for pre-1.0 minor bump cascading
    // When a pre-1.0 crate gets a minor bump, all its dependents must also release
    // so users can get the updated dependency version
    let pre1_triggers = expand_for_pre1_minor_bumps(workspace, &mut release_set, primary_crate);

    // Validate: publishable binaries cannot have unpinned dependencies
    for name in &release_set {
        let crate_info = workspace.get_crate(name).unwrap();
        if crate_info.is_binary && crate_info.is_publishable {
            let unpinned: Vec<_> = crate_info
                .internal_deps
                .iter()
                .filter(|(_, state)| state.is_unpinned())
                .map(|(dep_name, _)| dep_name.clone())
                .collect();
            if !unpinned.is_empty() {
                bail!(
                    "Binary crate '{}' has unpinned dependencies: {}. \
                     Binaries must pin all internal dependencies.",
                    name,
                    unpinned.join(", ")
                );
            }
        }
    }

    // Sort in topological order
    let release_names: Vec<&str> = release_set.iter().map(|s| s.as_str()).collect();
    let sorted = workspace.topological_sort(&release_names)?;

    // Create release items with calculated version bumps
    let mut releases = Vec::new();
    for name in sorted {
        let release = create_crate_release(workspace, &name, &release_set, &pre1_triggers, false)?;
        releases.push(release);
    }

    // Find the primary crate's new version
    let primary_version = releases
        .iter()
        .find(|r| r.name == primary_crate)
        .map(|r| r.new_version.clone())
        .unwrap_or_else(|| primary_info.version.clone());

    // Identify re-pin only actions (crates not in release set but with unpinned deps)
    let repin_only = find_repin_actions(workspace, &releases);

    // Find dependencies that will be pinned to already-published versions
    let dependency_pins = find_dependency_pins(workspace, &releases);

    // Find pinned dependencies with unreleased changes
    let stale_deps = find_stale_deps(workspace, &releases);

    // Find unpinned dependencies that have never been published (blocking issue)
    let unpublished_deps = find_unpublished_deps(workspace, &releases);

    // Collect external git dependencies from all crates in the release set
    let external_deps = collect_external_git_deps(workspace, &release_set);

    Ok(ReleasePlan {
        primary_crate: primary_crate.to_string(),
        primary_version,
        releases,
        repin_only,
        dependency_pins,
        stale_deps,
        unpublished_deps,
        external_deps,
        primary_has_changes,
        primary_last_tag,
    })
}

/// Build the set of crates that need to be released
///
/// Includes:
/// 1. The primary crate
/// 2. Additional crates explicitly requested (e.g., user-confirmed derive macros)
/// 3. Unpinned dependencies of all above (transitively)
///
/// Dependents (crates that depend on the primary) are NOT included,
/// even if they have unpinned deps. They will be handled via re-pin actions.
fn build_release_set(
    workspace: &Workspace,
    primary_crate: &str,
    additional_crates: &[String],
) -> Result<HashSet<String>> {
    let mut release_set = HashSet::new();

    // Add primary crate
    release_set.insert(primary_crate.to_string());

    // Include additional crates (already confirmed by user)
    for crate_name in additional_crates {
        release_set.insert(crate_name.clone());
    }

    // Include unpinned dependencies of all crates in the release set (transitively)
    // This handles the case where we need to release deps first
    // Clone the set to avoid borrow issues while iterating
    let initial_set: Vec<String> = release_set.iter().cloned().collect();
    for crate_name in initial_set {
        add_unpinned_dependencies(workspace, &crate_name, &mut release_set);
    }

    Ok(release_set)
}

/// Recursively add unpinned dependencies to the release set
///
/// Only includes unpinned deps that have actual changes since their last release.
/// Deps with no changes will just be pinned to their existing version.
fn add_unpinned_dependencies(
    workspace: &Workspace,
    crate_name: &str,
    release_set: &mut HashSet<String>,
) {
    if let Some(crate_info) = workspace.get_crate(crate_name) {
        for (dep_name, state) in &crate_info.internal_deps {
            if state.is_unpinned()
                && !release_set.contains(dep_name)
                && let Some(dep_info) = workspace.get_crate(dep_name)
                && (dep_info.has_changes() || dep_info.last_tag.is_none())
            {
                // Only include if the dep has changes or has never been released
                release_set.insert(dep_name.clone());
                // Recurse to get transitive unpinned deps
                add_unpinned_dependencies(workspace, dep_name, release_set);
            }
        }
    }
}

/// Expand release set to include dependents of pre-1.0 crates getting minor bumps
///
/// For pre-1.0 crates (major == 0), minor bumps are semver-breaking: a dependency
/// on `"0.1"` won't accept `0.2.0`. Dependents must release with updated version
/// requirements so users can get the new dependency version.
///
/// The `primary_crate` is always considered for cascading if it's pre-1.0, even
/// if it has no changes. This handles `--force` releases where the user can
/// select a minor bump interactively.
///
/// Returns a map of crate_name -> triggering_dependency for crates added due to
/// this expansion (used to set the correct ReleaseReason).
fn expand_for_pre1_minor_bumps(
    workspace: &Workspace,
    release_set: &mut HashSet<String>,
    primary_crate: &str,
) -> HashMap<String, String> {
    let mut pre1_triggers: HashMap<String, String> = HashMap::new();

    loop {
        let mut new_additions: Vec<(String, String)> = Vec::new();

        // Find crates in the release set that will get a pre-1.0 minor bump
        for crate_name in release_set.iter() {
            let Some(crate_info) = workspace.get_crate(crate_name) else {
                continue;
            };

            // Skip if not pre-1.0
            if crate_info.version.major != 0 {
                continue;
            }

            // Skip first releases - they're establishing the initial version
            if crate_info.is_first_release() {
                continue;
            }

            // Calculate what bump this crate will get
            let is_minor_bump = if crate_info.has_changes() {
                let bump = crate_info.calculate_bump();
                // For pre-1.0: Major becomes Minor (breaking), Minor stays Minor (feature)
                matches!(bump, BumpLevel::Major | BumpLevel::Minor)
            } else if crate_name == primary_crate {
                // Primary crate with no changes (--force): user can select any bump level
                // We cascade its dependents so they're included if user selects minor
                true
            } else {
                // Non-primary with no changes = patch bump, doesn't cascade
                false
            };

            if !is_minor_bump {
                continue;
            }

            // Find all publishable crates that depend on this one and aren't already in the release set
            for (other_name, other_info) in &workspace.crates {
                if release_set.contains(other_name) {
                    continue;
                }
                if !other_info.is_publishable {
                    continue;
                }
                if other_info.internal_deps.contains_key(crate_name) {
                    new_additions.push((other_name.clone(), crate_name.clone()));
                }
            }
        }

        if new_additions.is_empty() {
            break;
        }

        for (crate_name, trigger) in new_additions {
            release_set.insert(crate_name.clone());
            pre1_triggers.insert(crate_name, trigger);
        }
    }

    pre1_triggers
}

/// Expand the release plan when a version override triggers pre-1.0 minor cascading
///
/// When the user selects a minor bump for a pre-1.0 crate that was originally going
/// to get a patch bump, dependents need to be added to the release set.
///
/// This function:
/// 1. Updates the version for the specified crate
/// 2. Checks if this triggers a new pre-1.0 minor cascade
/// 3. Adds dependent crates to the release plan if needed
///
/// Returns the names of crates that were added due to this cascade.
pub(crate) fn expand_plan_for_version_override(
    workspace: &Workspace,
    plan: &mut ReleasePlan,
    crate_name: &str,
    new_version: Version,
) -> Result<Vec<String>> {
    // Get the current version from the release entry
    let current_version = plan
        .releases
        .iter()
        .find(|r| r.name == crate_name)
        .map(|r| r.current_version.clone())
        .ok_or_else(|| miette::miette!("Crate '{}' not found in release plan", crate_name))?;

    // Update the version in the plan
    plan.override_crate_version(crate_name, new_version.clone());

    // Check if this is a pre-1.0 minor bump
    let is_pre1_minor_bump =
        current_version.major == 0 && new_version.minor > current_version.minor;

    if !is_pre1_minor_bump {
        return Ok(vec![]);
    }

    // Find all crates currently in the release set
    let release_set: HashSet<String> = plan.releases.iter().map(|r| r.name.clone()).collect();

    // Iteratively find dependents that need to be added
    let mut added_crates: Vec<String> = Vec::new();
    let mut crates_to_check: Vec<String> = vec![crate_name.to_string()];

    while let Some(trigger_crate) = crates_to_check.pop() {
        // Find all publishable workspace crates that depend on this crate
        for (other_name, other_info) in &workspace.crates {
            // Skip if already in the release set or already added
            if release_set.contains(other_name) || added_crates.contains(other_name) {
                continue;
            }

            if !other_info.is_publishable {
                continue;
            }

            // Check if this crate depends on the trigger crate
            if other_info.internal_deps.contains_key(&trigger_crate) {
                added_crates.push(other_name.clone());

                // Check if the added crate would also cascade (if it has changes -> minor)
                if other_info.has_changes() {
                    let bump = other_info.calculate_bump();
                    if matches!(bump, BumpLevel::Major | BumpLevel::Minor)
                        && other_info.version.major == 0
                    {
                        // This crate will also get a minor bump, so check its dependents
                        crates_to_check.push(other_name.clone());
                    }
                }
            }
        }
    }

    if added_crates.is_empty() {
        return Ok(vec![]);
    }

    // Sort the added crates in topological order
    let all_crates: Vec<&str> = plan
        .releases
        .iter()
        .map(|r| r.name.as_str())
        .chain(added_crates.iter().map(|s| s.as_str()))
        .collect();
    let sorted = workspace.topological_sort(&all_crates)?;

    // Create release entries for the newly added crates and insert them in order
    for name in &sorted {
        if !added_crates.contains(name) {
            continue;
        }

        let crate_info = workspace
            .get_crate(name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", name))?;

        // Determine the triggering dependency (find which crate in release set it depends on)
        let trigger = crate_info
            .internal_deps
            .keys()
            .find(|dep| {
                release_set.contains(*dep) || added_crates.iter().any(|a| a == *dep && a != name)
            })
            .cloned()
            .unwrap_or_else(|| crate_name.to_string());

        let release = CrateRelease {
            name: name.clone(),
            current_version: crate_info.version.clone(),
            new_version: bump_version(&crate_info.version, BumpLevel::Patch),
            bump_type: BumpLevel::Patch,
            reason: ReleaseReason::Pre1MinorDependency {
                dependency: trigger,
            },
        };

        // Find the correct insertion position (after all dependencies)
        let pos = plan
            .releases
            .iter()
            .rposition(|r| crate_info.internal_deps.contains_key(&r.name))
            .map(|i| i + 1)
            .unwrap_or(plan.releases.len());

        plan.releases.insert(pos, release);
    }

    // Update repin_only: remove entries for crates that are now being released
    plan.repin_only
        .retain(|r| !added_crates.contains(&r.crate_name));

    Ok(added_crates)
}

/// Create a release entry for a single crate
///
/// When `use_current_version` is true (publish mode), the version from Cargo.toml
/// is used directly without bumping. This is for re-running publish after the
/// release branch was already prepared with the correct versions.
///
/// `pre1_triggers` maps crate names to the dependency that triggered their inclusion
/// due to pre-1.0 minor bump cascading. This is used to set the correct ReleaseReason.
fn create_crate_release(
    workspace: &Workspace,
    crate_name: &str,
    release_set: &HashSet<String>,
    pre1_triggers: &HashMap<String, String>,
    use_current_version: bool,
) -> Result<CrateRelease> {
    let crate_info = workspace
        .get_crate(crate_name)
        .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;

    let current_version = crate_info.version.clone();

    // Determine release reason and bump type
    let (reason, bump_type) = if crate_info.is_first_release() {
        // Include commits even for first release
        let commits: Vec<_> = crate_info
            .commits_since_tag
            .iter()
            .filter(|c| c.bump_type > BumpLevel::None)
            .cloned()
            .collect();
        let bump = crate_info.calculate_bump();
        (ReleaseReason::FirstRelease { commits }, bump)
    } else if crate_info.has_changes() {
        // Filter out commits with BumpLevel::None (reconcile, release, merge)
        let commits: Vec<_> = crate_info
            .commits_since_tag
            .iter()
            .filter(|c| c.bump_type > BumpLevel::None)
            .cloned()
            .collect();
        let bump = crate_info.calculate_bump();
        (ReleaseReason::HasChanges { commits }, bump)
    } else if let Some(trigger) = pre1_triggers.get(crate_name) {
        // Added due to pre-1.0 minor bump cascade
        (
            ReleaseReason::Pre1MinorDependency {
                dependency: trigger.clone(),
            },
            BumpLevel::Patch,
        )
    } else {
        // No direct changes, must be due to unpinned dependency
        let triggering_dep = crate_info
            .internal_deps
            .iter()
            .find(|(dep_name, state)| state.is_unpinned() && release_set.contains(*dep_name))
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "unknown".to_string());

        (
            ReleaseReason::UnpinnedDependency {
                dependency: triggering_dep,
            },
            BumpLevel::Patch, // Dependency-only bump is patch
        )
    };

    // Calculate new version
    // In publish mode, use current version from Cargo.toml (already set correctly)
    // In planning mode, calculate the bumped version
    let new_version = if use_current_version || crate_info.is_first_release() {
        current_version.clone()
    } else {
        bump_version(&current_version, bump_type)
    };

    Ok(CrateRelease {
        name: crate_name.to_string(),
        current_version,
        new_version,
        bump_type,
        reason,
    })
}

/// Find crates that need dependencies updated but aren't being released
///
/// This includes crates with ANY dependency (pinned or unpinned) to a crate
/// being released. Even pinned dependencies need their version numbers updated
/// when the target crate gets a new release.
fn find_repin_actions(workspace: &Workspace, releases: &[CrateRelease]) -> Vec<RepinAction> {
    let releasing: HashSet<_> = releases.iter().map(|r| r.name.as_str()).collect();

    let mut actions = Vec::new();

    for (crate_name, crate_info) in &workspace.crates {
        // Skip crates that are being released
        if releasing.contains(crate_name.as_str()) {
            continue;
        }

        // Non-publishable crates use workspace path deps and don't need repinning
        if !crate_info.is_publishable {
            continue;
        }

        // Check for ANY deps to released crates (pinned or unpinned)
        for dep_name in crate_info.internal_deps.keys() {
            if let Some(release) = releases.iter().find(|r| &r.name == dep_name) {
                actions.push(RepinAction {
                    crate_name: crate_name.clone(),
                    dependency: dep_name.clone(),
                    new_tag: release.tag(),
                });
            }
        }
    }

    // Sort for deterministic output
    actions.sort_by(|a, b| (&a.crate_name, &a.dependency).cmp(&(&b.crate_name, &b.dependency)));

    actions
}

/// Find dependencies of released crates that will be pinned to already-published versions
///
/// These are unpinned path deps that:
/// - Are NOT being released (not in the release set)
/// - Have been published before (have a last_tag)
fn find_dependency_pins(workspace: &Workspace, releases: &[CrateRelease]) -> Vec<DependencyPin> {
    let releasing: HashSet<_> = releases.iter().map(|r| r.name.as_str()).collect();

    let mut pins = Vec::new();

    for release in releases {
        if let Some(crate_info) = workspace.get_crate(&release.name) {
            for (dep_name, state) in &crate_info.internal_deps {
                // Only unpinned deps that aren't being released
                if state.is_unpinned()
                    && !releasing.contains(dep_name.as_str())
                    && let Some(dep_info) = workspace.get_crate(dep_name)
                    && let Some(last_tag) = &dep_info.last_tag
                    && let Some(version_str) = last_tag.split('@').next_back()
                    && let Ok(version) = semver::Version::parse(version_str)
                {
                    pins.push(DependencyPin {
                        crate_name: release.name.clone(),
                        dependency: dep_name.clone(),
                        version,
                    });
                }
            }
        }
    }

    // Sort for deterministic output
    pins.sort_by(|a, b| (&a.crate_name, &a.dependency).cmp(&(&b.crate_name, &b.dependency)));

    pins
}

/// Find pinned dependencies that have unreleased changes
///
/// These are pinned deps where the dependency crate has commits since the pinned tag.
/// This warns users that they might want to release the dependency first if they
/// depend on functionality added after the pinned version.
fn find_stale_deps(workspace: &Workspace, releases: &[CrateRelease]) -> Vec<StaleDependency> {
    let releasing: HashSet<_> = releases.iter().map(|r| r.name.as_str()).collect();

    let mut stale = Vec::new();

    for release in releases {
        if let Some(crate_info) = workspace.get_crate(&release.name) {
            for (dep_name, state) in &crate_info.internal_deps {
                // Only check pinned deps that aren't being released
                if let crate::workspace::DependencyState::Pinned { tag } = state
                    && !releasing.contains(dep_name.as_str())
                    && let Some(dep_info) = workspace.get_crate(dep_name)
                    && dep_info.has_changes()
                {
                    stale.push(StaleDependency {
                        crate_name: release.name.clone(),
                        dependency: dep_name.clone(),
                        pinned_tag: tag.clone(),
                        commits_since: dep_info.commits_since_tag.len(),
                    });
                }
            }
        }
    }

    // Sort for deterministic output
    stale.sort_by(|a, b| (&a.crate_name, &a.dependency).cmp(&(&b.crate_name, &b.dependency)));

    stale
}

/// Find dependencies that have never been published
///
/// These are internal deps (pinned or unpinned) that:
/// - Are NOT being released (not in the release set)
/// - Have NEVER been published (no last_tag)
///
/// For unpinned deps, this is rare because `add_unpinned_dependencies` includes
/// deps with no last_tag in the release set. However, pinned deps to unpublished
/// crates won't be auto-included and need to be flagged.
///
/// This is a blocking issue: the release cannot proceed because the dependency
/// doesn't exist in the registry.
fn find_unpublished_deps(
    workspace: &Workspace,
    releases: &[CrateRelease],
) -> Vec<UnpublishedDependency> {
    let releasing: HashSet<_> = releases.iter().map(|r| r.name.as_str()).collect();

    let mut unpublished = Vec::new();

    for release in releases {
        if let Some(crate_info) = workspace.get_crate(&release.name) {
            for dep_name in crate_info.internal_deps.keys() {
                // Check any internal dep that isn't being released
                if !releasing.contains(dep_name.as_str())
                    && let Some(dep_info) = workspace.get_crate(dep_name)
                    && dep_info.last_tag.is_none()
                {
                    unpublished.push(UnpublishedDependency {
                        crate_name: release.name.clone(),
                        dependency: dep_name.clone(),
                    });
                }
            }
        }
    }

    // Sort for deterministic output
    unpublished.sort_by(|a, b| (&a.crate_name, &a.dependency).cmp(&(&b.crate_name, &b.dependency)));

    unpublished
}

/// Collect external git dependencies from all crates in the release set
///
/// These are dependencies that must be published to a registry before
/// the release can be published (git deps are not allowed on crates.io).
fn collect_external_git_deps(
    workspace: &Workspace,
    release_set: &HashSet<String>,
) -> Vec<crate::workspace::ExternalGitDep> {
    use std::collections::HashMap;

    // Deduplicate by (git_url, commit) since multiple crates might depend on the same
    // Merge the crates lists when the same repo/commit has multiple crates
    let mut by_key: HashMap<(String, String), crate::workspace::ExternalGitDep> = HashMap::new();

    for crate_name in release_set {
        if let Some(crate_info) = workspace.get_crate(crate_name) {
            for dep in &crate_info.external_git_deps {
                let key = (dep.git_url.clone(), dep.commit.clone());
                by_key
                    .entry(key)
                    .and_modify(|existing| {
                        // Merge crates lists, avoiding duplicates
                        for crate_name in &dep.crates {
                            if !existing.crates.contains(crate_name) {
                                existing.crates.push(crate_name.clone());
                            }
                        }
                    })
                    .or_insert_with(|| dep.clone());
            }
        }
    }

    let mut deps: Vec<_> = by_key.into_values().collect();
    // Sort for deterministic output
    deps.sort_by(|a, b| (&a.git_url, &a.name).cmp(&(&b.git_url, &b.name)));
    // Also sort the crates within each dep for determinism
    for dep in &mut deps {
        dep.crates.sort();
    }
    deps
}

/// Extract crate names that had version bumps by comparing Cargo.toml files
///
/// Gets the list of changed Cargo.toml files from git, then parses each one
/// to compare the package version against the base ref version.
pub(crate) fn extract_bumped_crates(
    workspace: &Workspace,
    git: &dyn crate::services::GitOps,
    base_ref: &str,
) -> Vec<String> {
    let mut bumped_crates = Vec::new();

    // Get list of changed Cargo.toml files
    let changed_files = match git.changed_files(base_ref) {
        Ok(files) => files,
        Err(_) => return bumped_crates,
    };

    for file_path in changed_files {
        if !file_path.ends_with("Cargo.toml") {
            continue;
        }

        // Get crate directory from path (strip /Cargo.toml)
        let crate_dir = match std::path::Path::new(&file_path).parent() {
            Some(p) => p.to_string_lossy().to_string(),
            None => continue,
        };

        // Find which workspace crate this path belongs to
        let crate_name = workspace
            .crates
            .iter()
            .find(|(_, info)| info.path.to_string_lossy() == crate_dir)
            .map(|(name, _)| name.clone());

        let Some(crate_name) = crate_name else {
            continue;
        };

        // Get current version from workspace
        let Some(crate_info) = workspace.get_crate(&crate_name) else {
            continue;
        };
        let current_version = &crate_info.version;

        // Get old version from base ref
        let old_content = match git.show_file(base_ref, &file_path) {
            Ok(content) => content,
            Err(_) => continue, // File didn't exist in base ref (new crate)
        };

        let old_version = match parse_package_version(&old_content) {
            Some(v) => v,
            None => continue,
        };

        // Compare versions
        if current_version.to_string() != old_version {
            bumped_crates.push(crate_name);
        }
    }

    bumped_crates
}

/// Parse the package version from Cargo.toml content
fn parse_package_version(content: &str) -> Option<String> {
    let doc: toml::Table = content.parse().ok()?;
    let package = doc.get("package")?.as_table()?;
    let version = package.get("version")?.as_str()?;
    Some(version.to_string())
}

/// Create a release plan by extracting bumped crates from git history
///
/// This is used by cargo-publish when the release branch has already been
/// prepared and merged. Instead of re-computing from dependency state (which
/// is incorrect after merge), we extract the actual bumped crates by comparing
/// Cargo.toml versions against the base ref.
pub(crate) fn create_release_plan_from_git(
    workspace: &Workspace,
    primary_crate: &str,
    git: &dyn crate::services::GitOps,
    base_ref: &str,
) -> Result<ReleasePlan> {
    // Extract bumped crates by comparing versions
    let bumped_crates = extract_bumped_crates(workspace, git, base_ref);

    if bumped_crates.is_empty() {
        bail!("No version bumps found in release commit diff");
    }

    // Verify primary crate was bumped
    if !bumped_crates.contains(&primary_crate.to_string()) {
        bail!(
            "Primary crate '{}' was not found in release commit. Found: {}",
            primary_crate,
            bumped_crates.join(", ")
        );
    }

    // Get primary crate info for version
    let primary_info = workspace
        .get_crate(primary_crate)
        .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", primary_crate))?;

    // Build release set for external deps collection
    let release_set: HashSet<String> = bumped_crates.iter().cloned().collect();

    // Sort in topological order (this works on current state which is fine)
    let crate_refs: Vec<&str> = bumped_crates.iter().map(|s| s.as_str()).collect();
    let sorted = workspace.topological_sort(&crate_refs)?;

    // Create release entries using current versions from Cargo.toml
    let mut releases = Vec::new();
    for name in sorted {
        let crate_info = workspace
            .get_crate(&name)
            .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", name))?;

        let reason = if name == primary_crate {
            ReleaseReason::FirstRelease { commits: vec![] } // Simplified - actual reason not needed for publish
        } else {
            ReleaseReason::UnpinnedDependency {
                dependency: primary_crate.to_string(),
            }
        };

        releases.push(CrateRelease {
            name: name.clone(),
            current_version: crate_info.version.clone(),
            new_version: crate_info.version.clone(),
            bump_type: BumpLevel::None,
            reason,
        });
    }

    // Find dependencies that will be pinned to already-published versions
    let dependency_pins = find_dependency_pins(workspace, &releases);

    // Collect external git dependencies from all crates in the release set
    let external_deps = collect_external_git_deps(workspace, &release_set);

    Ok(ReleasePlan {
        primary_crate: primary_crate.to_string(),
        primary_version: primary_info.version.clone(),
        releases,
        repin_only: vec![],
        dependency_pins,
        stale_deps: vec![], // Not relevant for git-based plans (already on release branch)
        unpublished_deps: vec![], // Not relevant for git-based plans (already validated)
        external_deps,
        // When creating from git diff, we already know changes exist (version was bumped)
        primary_has_changes: true,
        primary_last_tag: primary_info.last_tag.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Workspace;
    use crate::workspace::fixtures;
    use crate::workspace::fixtures::{CrateBuilder, feat};
    use semver::Version;

    #[test]
    fn test_single_crate_release() {
        let workspace = fixtures::single_crate_with_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "my-crate");
        assert_eq!(plan.releases[0].new_version, Version::new(0, 2, 0)); // feat = minor
        assert!(plan.repin_only.is_empty());
        assert_eq!(plan.primary_crate, "my-crate");
        assert_eq!(plan.primary_version, Version::new(0, 2, 0));
    }

    #[test]
    fn test_single_crate_no_changes_returns_flag() {
        let workspace = fixtures::single_crate_no_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        // Plan succeeds but indicates no changes
        assert!(!plan.primary_has_changes);
        assert!(plan.primary_last_tag.is_some());
    }

    #[test]
    fn test_first_release() {
        let workspace = fixtures::single_crate_first_release();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        assert_eq!(plan.releases.len(), 1);
        // First release keeps current version
        assert_eq!(plan.releases[0].new_version, Version::new(0, 1, 0));
        assert!(matches!(
            plan.releases[0].reason,
            ReleaseReason::FirstRelease { .. }
        ));
    }

    #[test]
    fn test_pinned_dep_not_included_in_release() {
        let workspace = fixtures::two_crates_pinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases, crate-b is pinned so not included in releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // But crate-b still needs its dependency version updated
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
        assert_eq!(plan.repin_only[0].dependency, "crate-a");
    }

    #[test]
    fn test_unpinned_dependent_released_with_pre1_minor() {
        // With pre-1.0 minor cascade: when crate-a gets a minor bump,
        // crate-b (which depends on it) must also release
        let workspace = fixtures::two_crates_unpinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both crates release due to pre-1.0 minor cascade
        assert_eq!(plan.releases.len(), 2);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));

        // No repin actions needed - both are released
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_non_publishable_crate_excluded_from_pre1_cascade() {
        // A binary with publish=false depends on a library via an unpinned path dep.
        // Releasing the library should not pull the binary into the release set,
        // even when the library gets a pre-1.0 minor bump.
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a").commit(feat("new API")).build(),
                CrateBuilder::new("app")
                    .binary()
                    .not_publishable()
                    .unpinned_dep("crate-a")
                    .build(),
            ],
        );
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only the library releases; the non-publishable binary is excluded
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // No repin actions for non-publishable crates
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_unpinned_dependent_gets_repin() {
        let workspace = fixtures::two_crates_unpinned_no_b_changes();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // crate-b should have a repin action
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
    }

    #[test]
    fn test_transitive_dependents_released_with_pre1_minor() {
        // With pre-1.0 minor cascade: all crates with feat commits get minor bumps,
        // which cascade transitively
        let workspace = fixtures::three_crates_transitive();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // All three crates release due to pre-1.0 minor cascade
        assert_eq!(plan.releases.len(), 3);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));
        assert!(names.contains(&"crate-c"));

        // No repin actions - all are released
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_diamond_dependency_all_release_with_pre1_minor() {
        // With pre-1.0 minor cascade: all crates with feat commits cascade
        let workspace = fixtures::diamond_dependency();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // All four crates release due to pre-1.0 minor cascade
        assert_eq!(plan.releases.len(), 4);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));
        assert!(names.contains(&"crate-c"));
        assert!(names.contains(&"crate-d"));

        // No repin actions - all are released
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_breaking_change_major_bump() {
        let workspace = fixtures::breaking_change();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        assert_eq!(plan.releases[0].bump_type, BumpLevel::Major);
        // Pre-1.0 versions: breaking changes bump minor (0.1.0 -> 0.2.0)
        assert_eq!(plan.releases[0].new_version, Version::new(0, 2, 0));
    }

    #[test]
    fn test_mixed_dependencies() {
        let workspace = fixtures::mixed_dependencies();
        let plan = create_release_plan(&workspace, "core").unwrap();

        // Only core releases
        // app has unpinned dep to core, so gets a repin action
        // utils is not affected (app's dep to utils is pinned)
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "core");

        // app should have a repin action for core
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "app");
        assert_eq!(plan.repin_only[0].dependency, "core");
    }

    #[test]
    fn test_repin_actions_for_dependents_patch_only() {
        // When releasing with a patch bump, dependents just get repin actions (no cascade)
        let workspace = fixtures::two_crates_unpinned_no_b_changes();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases (fix commit = patch bump, doesn't cascade)
        assert_eq!(plan.releases.len(), 1);

        // crate-b has dep to crate-a, so gets a repin action
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
    }

    #[test]
    fn test_binary_with_unpinned_dep_fails() {
        let workspace = fixtures::binary_with_unpinned_dep();
        let result = create_release_plan(&workspace, "my-bin");

        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("unpinned dependencies"));
        assert!(err.contains("my-bin"));
    }

    #[test]
    fn test_extract_bumped_crates() {
        use crate::services::fake::FakeGitOps;
        use crate::workspace::{CrateInfo, Workspace};

        // Create a workspace with two crates (current versions are 0.1.0)
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("main-crate", Version::new(0, 1, 0), "crates/main"),
                CrateInfo::new("proc-macro", Version::new(0, 1, 0), "crates/proc-macro"),
            ],
        );

        // Set up fake git: both Cargo.toml files changed, old versions were 0.0.0
        let git = FakeGitOps::new()
            .with_changed_files(vec![
                "crates/main/Cargo.toml",
                "crates/proc-macro/Cargo.toml",
            ])
            .with_file_content(
                "origin/main",
                "crates/main/Cargo.toml",
                "[package]\nname = \"main-crate\"\nversion = \"0.0.0\"\n",
            )
            .with_file_content(
                "origin/main",
                "crates/proc-macro/Cargo.toml",
                "[package]\nname = \"proc-macro\"\nversion = \"0.0.0\"\n",
            );

        let bumped = extract_bumped_crates(&workspace, &git, "origin/main");

        assert_eq!(bumped.len(), 2);
        assert!(bumped.contains(&"main-crate".to_string()));
        assert!(bumped.contains(&"proc-macro".to_string()));
    }

    #[test]
    fn test_extract_bumped_crates_ignores_unchanged_versions() {
        use crate::services::fake::FakeGitOps;
        use crate::workspace::{CrateInfo, Workspace};

        // Current version is 0.1.0
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(0, 1, 0),
                "crates/my-crate",
            )],
        );

        // File changed but version is the same (only deps changed)
        let git = FakeGitOps::new()
            .with_changed_files(vec!["crates/my-crate/Cargo.toml"])
            .with_file_content(
                "origin/main",
                "crates/my-crate/Cargo.toml",
                "[package]\nname = \"my-crate\"\nversion = \"0.1.0\"\n",
            );

        let bumped = extract_bumped_crates(&workspace, &git, "origin/main");

        // Should not find any bumped crates (version unchanged)
        assert!(bumped.is_empty());
    }

    #[test]
    fn test_create_release_plan_from_git() {
        use crate::services::fake::FakeGitOps;
        use crate::workspace::{CrateInfo, DependencyState, Workspace};

        // Create a workspace with two crates - proc-macro depends on nothing,
        // main depends on proc-macro. Current versions are 0.1.0.
        let mut main_crate = CrateInfo::new("main-crate", Version::new(0, 1, 0), "crates/main");
        main_crate.internal_deps.insert(
            "proc-macro".to_string(),
            DependencyState::Pinned {
                tag: "proc-macro@0.1.0".to_string(),
            },
        );

        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("proc-macro", Version::new(0, 1, 0), "crates/proc-macro"),
                main_crate,
            ],
        );

        // Set up fake git: both files changed, old versions were 0.0.0
        let git = FakeGitOps::new()
            .with_changed_files(vec![
                "crates/main/Cargo.toml",
                "crates/proc-macro/Cargo.toml",
            ])
            .with_file_content(
                "origin/main",
                "crates/main/Cargo.toml",
                "[package]\nname = \"main-crate\"\nversion = \"0.0.0\"\n",
            )
            .with_file_content(
                "origin/main",
                "crates/proc-macro/Cargo.toml",
                "[package]\nname = \"proc-macro\"\nversion = \"0.0.0\"\n",
            );

        let plan =
            create_release_plan_from_git(&workspace, "main-crate", &git, "origin/main").unwrap();

        // Should have both crates in the release plan
        assert_eq!(plan.releases.len(), 2);

        // Both crates should be in the plan
        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"main-crate"));
        assert!(names.contains(&"proc-macro"));
    }

    #[test]
    fn test_stale_pinned_dependency_detected() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: crate-a has pinned dep on crate-b, but crate-b has unreleased changes
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .pinned_dep("crate-b", "crate-b@0.1.0")
                    .commit(feat("add feature"))
                    .build(),
                CrateBuilder::new("crate-b")
                    .commit(feat("new feature in b")) // Unreleased changes
                    .build(),
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // Should detect stale dependency
        assert_eq!(plan.stale_deps.len(), 1);
        assert_eq!(plan.stale_deps[0].crate_name, "crate-a");
        assert_eq!(plan.stale_deps[0].dependency, "crate-b");
        assert_eq!(plan.stale_deps[0].pinned_tag, "crate-b@0.1.0");
        assert_eq!(plan.stale_deps[0].commits_since, 1);
    }

    #[test]
    fn test_pinned_dependency_no_changes_not_stale() {
        use crate::workspace::fixtures::CrateBuilder;

        // Create workspace: crate-a has pinned dep on crate-b, but crate-b has no changes
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .pinned_dep("crate-b", "crate-b@0.1.0")
                    .no_last_tag() // First release
                    .build(),
                CrateBuilder::new("crate-b").build(), // No changes since last tag
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Should NOT detect stale dependency (crate-b has no unreleased changes)
        assert!(plan.stale_deps.is_empty());
    }

    #[test]
    fn test_additional_crates_included_in_release() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: main-crate has pinned dep on main-crate-derive
        // Both have changes
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("main-crate")
                    .pinned_dep("main-crate-derive", "main-crate-derive@0.1.0")
                    .commit(feat("add feature"))
                    .build(),
                CrateBuilder::new("main-crate-derive")
                    .proc_macro()
                    .commit(feat("improve derive macro"))
                    .build(),
            ],
        );

        // Without additional crates - only main-crate releases
        let plan = create_release_plan(&workspace, "main-crate").unwrap();
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "main-crate");

        // With additional crates - both release
        let additional = vec!["main-crate-derive".to_string()];
        let plan =
            create_release_plan_with_additions(&workspace, "main-crate", &additional).unwrap();

        assert_eq!(plan.releases.len(), 2);
        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"main-crate"));
        assert!(names.contains(&"main-crate-derive"));
    }

    #[test]
    fn test_unpublished_pinned_dependency_detected() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: crate-a has PINNED dep on crate-b, but crate-b has never been published
        // (pinned to a tag that doesn't correspond to a published release)
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .pinned_dep("crate-b", "crate-b@0.1.0") // Pinned, so not auto-included
                    .commit(feat("add feature"))
                    .no_last_tag() // First release
                    .build(),
                CrateBuilder::new("crate-b")
                    .no_last_tag() // Never published - this is the problem!
                    .build(),
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases (crate-b is pinned, not auto-included)
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // Should detect unpublished dependency
        assert_eq!(plan.unpublished_deps.len(), 1);
        assert_eq!(plan.unpublished_deps[0].crate_name, "crate-a");
        assert_eq!(plan.unpublished_deps[0].dependency, "crate-b");
    }

    #[test]
    fn test_unpublished_unpinned_dependency_auto_included() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: crate-a has UNPINNED dep on crate-b, crate-b never published
        // With unpinned deps to unpublished crates, they get auto-included in the release
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .unpinned_dep("crate-b")
                    .commit(feat("add feature"))
                    .no_last_tag()
                    .build(),
                CrateBuilder::new("crate-b")
                    .no_last_tag() // Never published - but will be auto-included
                    .build(),
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both crates should be released (crate-b auto-included because no last_tag)
        assert_eq!(plan.releases.len(), 2);

        // Should NOT detect unpublished dependency since crate-b is being released
        assert!(plan.unpublished_deps.is_empty());
    }

    #[test]
    fn test_published_pinned_dependency_not_flagged() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: crate-a has pinned dep on crate-b, crate-b was published
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .pinned_dep("crate-b", "crate-b@0.1.0")
                    .commit(feat("add feature"))
                    .no_last_tag()
                    .build(),
                CrateBuilder::new("crate-b")
                    // Has a last_tag (was published before)
                    .build(),
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);

        // Should NOT detect unpublished dependency since crate-b was published
        assert!(plan.unpublished_deps.is_empty());
    }

    #[test]
    fn test_published_unpinned_dependency_not_flagged() {
        use crate::workspace::fixtures::{CrateBuilder, feat};

        // Create workspace: crate-a has unpinned dep on crate-b, crate-b was previously published
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a")
                    .unpinned_dep("crate-b")
                    .commit(feat("add feature"))
                    .no_last_tag()
                    .build(),
                CrateBuilder::new("crate-b")
                    // Has a last_tag (was published before), no changes since
                    .build(),
            ],
        );

        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);

        // Should NOT detect unpublished dependency since crate-b was published
        assert!(plan.unpublished_deps.is_empty());

        // crate-b should show up in dependency_pins instead
        assert_eq!(plan.dependency_pins.len(), 1);
        assert_eq!(plan.dependency_pins[0].dependency, "crate-b");
    }

    // ==========================================================================
    // Pre-1.0 minor bump cascade tests
    // ==========================================================================

    #[test]
    fn test_pre1_minor_cascades_to_pinned_dependents() {
        // When a pre-1.0 crate gets a minor bump, dependents must also release
        let workspace = fixtures::pre1_minor_cascade_pinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both crates should be released
        assert_eq!(plan.releases.len(), 2);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));

        // crate-a gets minor bump (feat commit)
        let release_a = plan.releases.iter().find(|r| r.name == "crate-a").unwrap();
        assert_eq!(release_a.new_version, Version::new(0, 2, 0));

        // crate-b gets patch bump (no changes, just cascade)
        let release_b = plan.releases.iter().find(|r| r.name == "crate-b").unwrap();
        assert_eq!(release_b.new_version, Version::new(0, 1, 1));
        assert!(matches!(
            release_b.reason,
            ReleaseReason::Pre1MinorDependency { .. }
        ));
    }

    #[test]
    fn test_pre1_patch_does_not_cascade() {
        // Patch bumps don't cascade - users can get patch updates without releasing dependents
        let workspace = fixtures::pre1_patch_no_cascade();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // crate-b gets repin action, not release
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
    }

    #[test]
    fn test_pre1_minor_cascade_transitive() {
        // A (minor) -> B (has changes, minor) -> C (no changes, patch)
        let workspace = fixtures::pre1_minor_cascade_transitive();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // All three crates should be released
        assert_eq!(plan.releases.len(), 3);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));
        assert!(names.contains(&"crate-c"));

        // crate-b gets minor (has its own changes)
        let release_b = plan.releases.iter().find(|r| r.name == "crate-b").unwrap();
        assert_eq!(release_b.new_version, Version::new(0, 2, 0));

        // crate-c gets patch (added due to cascade, no changes)
        let release_c = plan.releases.iter().find(|r| r.name == "crate-c").unwrap();
        assert_eq!(release_c.new_version, Version::new(0, 1, 1));
    }

    #[test]
    fn test_pre1_minor_cascade_stops_at_patch() {
        // A (minor) -> B (no changes, patch) -> C (not cascaded)
        let workspace = fixtures::pre1_minor_cascade_stops_at_patch();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only A and B release, not C
        assert_eq!(plan.releases.len(), 2);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));
        assert!(!names.contains(&"crate-c"));

        // crate-c gets repin action (for crate-b being released)
        let repin_crates: Vec<&str> = plan
            .repin_only
            .iter()
            .map(|r| r.crate_name.as_str())
            .collect();
        assert!(repin_crates.contains(&"crate-c"));
    }

    #[test]
    fn test_post1_minor_does_not_cascade() {
        // Post-1.0 minor bumps don't cascade (semver allows "1.x" to accept "1.y")
        let workspace = fixtures::post1_minor_no_cascade();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");
        assert_eq!(plan.releases[0].new_version, Version::new(1, 1, 0));

        // crate-b just gets repin action
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
    }

    #[test]
    fn test_pre1_minor_cascade_reason_description() {
        let reason = ReleaseReason::Pre1MinorDependency {
            dependency: "my-dep".to_string(),
        };
        assert_eq!(reason.description(), "pre-1.0 minor bump (my-dep)");
    }

    #[test]
    fn test_pre1_force_release_cascades_dependents() {
        // When using --force on a pre-1.0 crate with no changes,
        // direct dependents should be included (user can select minor)
        let workspace = fixtures::pre1_force_release_cascade();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // crate-a and crate-b should be in the release
        // crate-c is NOT included because crate-b has no changes (patch bump, doesn't cascade)
        assert_eq!(plan.releases.len(), 2);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));
        assert!(!names.contains(&"crate-c")); // Not cascaded because crate-b gets patch

        // crate-a has no changes, so it defaults to patch (can be overridden by user to minor)
        let release_a = plan.releases.iter().find(|r| r.name == "crate-a").unwrap();
        assert_eq!(release_a.bump_type, BumpLevel::Patch);

        // crate-b is added due to cascade
        let release_b = plan.releases.iter().find(|r| r.name == "crate-b").unwrap();
        assert!(matches!(
            release_b.reason,
            ReleaseReason::Pre1MinorDependency { .. }
        ));

        // crate-c gets a repin action (crate-b is being released)
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-c");
    }

    // ==========================================================================
    // expand_plan_for_version_override tests
    // ==========================================================================

    #[test]
    fn test_expand_plan_no_expansion_for_patch_bump() {
        // When user selects patch, no cascade should occur
        let workspace = fixtures::pre1_patch_no_cascade();
        let mut plan = create_release_plan(&workspace, "crate-a").unwrap();

        // crate-a has fix commit -> patch bump, no dependents added initially
        assert_eq!(plan.releases.len(), 1);

        // User confirms patch (same as suggested) - no expansion
        let new_crates = expand_plan_for_version_override(
            &workspace,
            &mut plan,
            "crate-a",
            Version::new(0, 1, 1), // Patch bump
        )
        .unwrap();

        assert!(new_crates.is_empty());
        assert_eq!(plan.releases.len(), 1);
    }

    #[test]
    fn test_expand_plan_no_expansion_for_post_1_0() {
        // Post-1.0 minor bumps don't cascade
        let workspace = fixtures::post1_minor_no_cascade();
        let mut plan = create_release_plan(&workspace, "crate-a").unwrap();

        assert_eq!(plan.releases.len(), 1);

        // User selects minor for post-1.0 crate - no cascade
        let new_crates = expand_plan_for_version_override(
            &workspace,
            &mut plan,
            "crate-a",
            Version::new(1, 1, 0), // Minor bump for 1.0.0
        )
        .unwrap();

        assert!(new_crates.is_empty());
        assert_eq!(plan.releases.len(), 1);
    }

    #[test]
    fn test_expand_plan_cascades_on_pre1_minor_override() {
        // When user selects minor for pre-1.0 crate that was suggested patch,
        // dependents should be added
        let workspace = fixtures::pre1_patch_no_cascade();
        let mut plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Initially only crate-a (fix commit -> patch bump)
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");

        // User overrides to minor bump
        let new_crates = expand_plan_for_version_override(
            &workspace,
            &mut plan,
            "crate-a",
            Version::new(0, 2, 0), // Minor bump
        )
        .unwrap();

        // crate-b should be added due to cascade
        assert_eq!(new_crates, vec!["crate-b"]);
        assert_eq!(plan.releases.len(), 2);

        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"crate-a"));
        assert!(names.contains(&"crate-b"));

        // crate-b should have Pre1MinorDependency reason
        let release_b = plan.releases.iter().find(|r| r.name == "crate-b").unwrap();
        assert!(matches!(
            release_b.reason,
            ReleaseReason::Pre1MinorDependency { .. }
        ));

        // repin_only should no longer contain crate-b
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_expand_plan_transitive_cascade() {
        use crate::workspace::fixtures::{CrateBuilder, fix};

        // A -> B -> C, all pre-1.0
        // A has fix (patch), B has feat (minor), C has no changes
        // When user overrides A to minor:
        // - B is added (depends on A)
        // - C is added (B has feat -> minor, cascades)
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateBuilder::new("crate-a").commit(fix("bug fix")).build(),
                CrateBuilder::new("crate-b")
                    .pinned_dep("crate-a", "crate-a@0.1.0")
                    .commit(fixtures::feat("new feature")) // Has changes -> minor
                    .build(),
                CrateBuilder::new("crate-c")
                    .pinned_dep("crate-b", "crate-b@0.1.0")
                    // No changes
                    .build(),
            ],
        );

        let mut plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Initially only crate-a (fix -> patch, no cascade)
        assert_eq!(plan.releases.len(), 1);

        // User overrides to minor
        let new_crates = expand_plan_for_version_override(
            &workspace,
            &mut plan,
            "crate-a",
            Version::new(0, 2, 0),
        )
        .unwrap();

        // Both B and C should be added
        // B because it depends on A (which got minor bump)
        // C because B has feat commit -> will get minor bump -> cascades
        assert_eq!(new_crates.len(), 2);
        assert!(new_crates.contains(&"crate-b".to_string()));
        assert!(new_crates.contains(&"crate-c".to_string()));

        assert_eq!(plan.releases.len(), 3);
    }

    #[test]
    fn test_expand_plan_version_is_updated() {
        let workspace = fixtures::pre1_patch_no_cascade();
        let mut plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Initial version should be patch bump
        assert_eq!(plan.releases[0].new_version, Version::new(0, 1, 1));

        // Override to minor
        expand_plan_for_version_override(&workspace, &mut plan, "crate-a", Version::new(0, 2, 0))
            .unwrap();

        // Version should be updated
        let release_a = plan.releases.iter().find(|r| r.name == "crate-a").unwrap();
        assert_eq!(release_a.new_version, Version::new(0, 2, 0));
    }
}
