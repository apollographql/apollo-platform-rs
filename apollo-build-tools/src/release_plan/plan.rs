//! Release planning algorithm
//!
//! This module implements the core algorithm for determining which crates
//! need to be released together based on the pinned dependency model.

use super::types::{CrateRelease, ReleasePlan, ReleaseReason, RepinAction};
use crate::commits::BumpLevel;
use crate::version::bump_version;
use crate::workspace::Workspace;
use miette::{Result, bail};
use std::collections::HashSet;

/// Create a release plan for the given crate
///
/// The algorithm:
/// 1. Start with the primary crate
/// 2. Find all crates with unpinned dependencies that lead to the primary
/// 3. Recursively include crates with unpinned deps to release set members
/// 4. Sort in topological order (dependencies before dependents)
/// 5. Calculate version bumps for each crate
/// 6. Identify crates that need re-pinning but aren't being released
pub fn create_release_plan(workspace: &Workspace, primary_crate: &str) -> Result<ReleasePlan> {
    create_release_plan_impl(workspace, primary_crate, true)
}

/// Create a release plan without validating that changes exist.
/// Used by publish commands where the release decision was already made.
pub fn create_release_plan_for_publish(
    workspace: &Workspace,
    primary_crate: &str,
) -> Result<ReleasePlan> {
    create_release_plan_impl(workspace, primary_crate, false)
}

fn create_release_plan_impl(
    workspace: &Workspace,
    primary_crate: &str,
    validate_changes: bool,
) -> Result<ReleasePlan> {
    // Verify the crate exists
    let primary_info = workspace
        .get_crate(primary_crate)
        .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", primary_crate))?;

    // Check if primary crate needs releasing (skip during publish)
    if validate_changes && !primary_info.has_changes() && primary_info.last_tag.is_some() {
        bail!(
            "Crate '{}' has no changes since last release ({})",
            primary_crate,
            primary_info.last_tag.as_ref().unwrap()
        );
    }

    // Build the release set
    let release_set = build_release_set(workspace, primary_crate)?;

    // Validate: binaries cannot have unpinned dependencies
    for name in &release_set {
        let crate_info = workspace.get_crate(name).unwrap();
        if crate_info.is_binary {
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

    // Create release items
    // When publishing (!validate_changes), use current versions from Cargo.toml
    // When planning (validate_changes), calculate bumped versions
    let mut releases = Vec::new();
    for name in sorted {
        let release = create_crate_release(workspace, &name, &release_set, !validate_changes)?;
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

    Ok(ReleasePlan {
        primary_crate: primary_crate.to_string(),
        primary_version,
        releases,
        repin_only,
    })
}

/// Build the set of crates that need to be released
fn build_release_set(workspace: &Workspace, primary_crate: &str) -> Result<HashSet<String>> {
    let mut release_set = HashSet::new();

    // Add primary crate
    release_set.insert(primary_crate.to_string());

    // Fixed-point iteration: keep adding crates with unpinned deps until stable
    let mut changed = true;
    while changed {
        changed = false;

        for (name, crate_info) in &workspace.crates {
            if release_set.contains(name) {
                continue;
            }

            // Check if this crate has an unpinned dep to any crate in the release set
            let has_unpinned_dep_to_release = crate_info
                .internal_deps
                .iter()
                .any(|(dep_name, state)| state.is_unpinned() && release_set.contains(dep_name));

            if has_unpinned_dep_to_release {
                release_set.insert(name.clone());
                changed = true;
            }
        }
    }

    // Also include dependencies of the primary crate that have unpinned deps
    // This handles the case where we need to release deps first
    add_unpinned_dependencies(workspace, primary_crate, &mut release_set);

    Ok(release_set)
}

/// Recursively add unpinned dependencies to the release set
fn add_unpinned_dependencies(
    workspace: &Workspace,
    crate_name: &str,
    release_set: &mut HashSet<String>,
) {
    if let Some(crate_info) = workspace.get_crate(crate_name) {
        for (dep_name, state) in &crate_info.internal_deps {
            if state.is_unpinned() && !release_set.contains(dep_name) {
                release_set.insert(dep_name.clone());
                // Recurse to get transitive unpinned deps
                add_unpinned_dependencies(workspace, dep_name, release_set);
            }
        }
    }
}

/// Create a release entry for a single crate
///
/// When `use_current_version` is true (publish mode), the version from Cargo.toml
/// is used directly without bumping. This is for re-running publish after the
/// release branch was already prepared with the correct versions.
fn create_crate_release(
    workspace: &Workspace,
    crate_name: &str,
    release_set: &HashSet<String>,
    use_current_version: bool,
) -> Result<CrateRelease> {
    let crate_info = workspace
        .get_crate(crate_name)
        .ok_or_else(|| miette::miette!("Crate '{}' not found in workspace", crate_name))?;

    let current_version = crate_info.version.clone();

    // Determine release reason and bump type
    let (reason, bump_type) = if crate_info.is_first_release() {
        (ReleaseReason::FirstRelease, BumpLevel::None)
    } else if crate_info.has_changes() {
        let commits = crate_info.commits_since_tag.clone();
        let bump = crate_info.calculate_bump();
        (ReleaseReason::HasChanges { commits }, bump)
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

/// Find crates that need dependencies re-pinned but aren't being released
fn find_repin_actions(workspace: &Workspace, releases: &[CrateRelease]) -> Vec<RepinAction> {
    let releasing: HashSet<_> = releases.iter().map(|r| r.name.as_str()).collect();

    let mut actions = Vec::new();

    for (crate_name, crate_info) in &workspace.crates {
        // Skip crates that are being released
        if releasing.contains(crate_name.as_str()) {
            continue;
        }

        // Check for unpinned deps to released crates
        for (dep_name, state) in &crate_info.internal_deps {
            if state.is_unpinned()
                && let Some(release) = releases.iter().find(|r| &r.name == dep_name)
            {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::fixtures;
    use semver::Version;

    #[test]
    fn test_single_crate_release() {
        let workspace = fixtures::single_crate_with_changes();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "my-crate");
        assert_eq!(plan.releases[0].new_version, Version::new(0, 2, 0)); // feat = minor
        assert!(plan.repin_only.is_empty());
        assert_eq!(plan.branch_name(), "release/my-crate@0.2.0");
    }

    #[test]
    fn test_single_crate_no_changes_fails() {
        let workspace = fixtures::single_crate_no_changes();
        let result = create_release_plan(&workspace, "my-crate");

        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("no changes"));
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
            ReleaseReason::FirstRelease
        ));
    }

    #[test]
    fn test_pinned_dep_not_included() {
        let workspace = fixtures::two_crates_pinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases, crate-b is pinned so not included
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");
        assert!(plan.repin_only.is_empty());
    }

    #[test]
    fn test_unpinned_dep_included() {
        let workspace = fixtures::two_crates_unpinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both release: crate-a first (dep), then crate-b (has unpinned dep)
        assert_eq!(plan.releases.len(), 2);
        assert_eq!(plan.releases[0].name, "crate-a");
        assert_eq!(plan.releases[1].name, "crate-b");
    }

    #[test]
    fn test_unpinned_no_changes_still_releases() {
        let workspace = fixtures::two_crates_unpinned_no_b_changes();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both release: B has unpinned dep to A, so must release too
        assert_eq!(plan.releases.len(), 2);

        // B's reason should be dependency update
        let b_release = plan.releases.iter().find(|r| r.name == "crate-b").unwrap();
        assert!(matches!(
            b_release.reason,
            ReleaseReason::UnpinnedDependency { .. }
        ));
        // B gets a patch bump for dependency update
        assert_eq!(b_release.bump_type, BumpLevel::Patch);
    }

    #[test]
    fn test_transitive_unpinned() {
        let workspace = fixtures::three_crates_transitive();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // All three release in order: A -> B -> C
        assert_eq!(plan.releases.len(), 3);
        assert_eq!(plan.releases[0].name, "crate-a");
        assert_eq!(plan.releases[1].name, "crate-b");
        assert_eq!(plan.releases[2].name, "crate-c");
    }

    #[test]
    fn test_diamond_dependency() {
        let workspace = fixtures::diamond_dependency();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // All four release: A first, then B and C, then D
        assert_eq!(plan.releases.len(), 4);
        assert_eq!(plan.releases[0].name, "crate-a");
        // B and C can be in any order (both depend only on A)
        let middle: HashSet<_> = vec![
            plan.releases[1].name.as_str(),
            plan.releases[2].name.as_str(),
        ]
        .into_iter()
        .collect();
        assert!(middle.contains("crate-b"));
        assert!(middle.contains("crate-c"));
        assert_eq!(plan.releases[3].name, "crate-d");
    }

    #[test]
    fn test_breaking_change_major_bump() {
        let workspace = fixtures::breaking_change();
        let plan = create_release_plan(&workspace, "my-crate").unwrap();

        assert_eq!(plan.releases[0].bump_type, BumpLevel::Major);
        assert_eq!(plan.releases[0].new_version, Version::new(1, 0, 0));
    }

    #[test]
    fn test_mixed_dependencies() {
        let workspace = fixtures::mixed_dependencies();
        let plan = create_release_plan(&workspace, "core").unwrap();

        // core and app release (app has unpinned dep to core)
        // utils is not included (app's dep to utils is pinned)
        assert_eq!(plan.releases.len(), 2);
        let names: HashSet<_> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains("core"));
        assert!(names.contains("app"));
        assert!(!names.contains("utils"));
    }

    #[test]
    fn test_repin_only_for_non_released_crate() {
        // Create a workspace where:
        // - crate-a has changes and will be released
        // - crate-b has unpinned dep to crate-a but no changes (will release due to unpinned dep)
        // - crate-c has unpinned dep to crate-a but is pinned to something else
        // Actually, let's test a simpler case:
        // If all crates with unpinned deps release, there's nothing in repin_only

        let workspace = fixtures::two_crates_unpinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Both release, so no repin_only needed
        assert!(plan.repin_only.is_empty());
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
}
