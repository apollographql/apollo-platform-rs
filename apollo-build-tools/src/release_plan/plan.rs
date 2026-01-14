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
/// 2. Include any unpinned dependencies (transitively)
/// 3. Sort in topological order (dependencies before dependents)
/// 4. Calculate version bumps for each crate
/// 5. Identify dependents that need re-pinning (but won't be released)
pub(crate) fn create_release_plan(
    workspace: &Workspace,
    primary_crate: &str,
) -> Result<ReleasePlan> {
    create_release_plan_impl(workspace, primary_crate, true)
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

    // Collect external git dependencies from all crates in the release set
    let external_deps = collect_external_git_deps(workspace, &release_set);

    Ok(ReleasePlan {
        primary_crate: primary_crate.to_string(),
        primary_version,
        releases,
        repin_only,
        external_deps,
    })
}

/// Build the set of crates that need to be released
///
/// Only includes:
/// 1. The primary crate
/// 2. Unpinned dependencies of the primary crate (transitively)
///
/// Dependents (crates that depend on the primary) are NOT included,
/// even if they have unpinned deps. They will be handled via re-pin actions.
fn build_release_set(workspace: &Workspace, primary_crate: &str) -> Result<HashSet<String>> {
    let mut release_set = HashSet::new();

    // Add primary crate
    release_set.insert(primary_crate.to_string());

    // Include unpinned dependencies of the primary crate (transitively)
    // This handles the case where we need to release deps first
    add_unpinned_dependencies(workspace, primary_crate, &mut release_set);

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
        // Filter out commits with BumpLevel::None (reconcile, release, merge)
        let commits: Vec<_> = crate_info
            .commits_since_tag
            .iter()
            .filter(|c| c.bump_type > BumpLevel::None)
            .cloned()
            .collect();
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

/// Extract crate names that had version bumps from a git diff
///
/// Parses unified diff format looking for Cargo.toml files that had their
/// version field changed. Returns the crate names that were bumped.
pub(crate) fn extract_bumped_crates_from_diff(diff: &str, workspace: &Workspace) -> Vec<String> {
    use std::path::Path;

    let mut bumped_crates = Vec::new();
    let mut current_file: Option<String> = None;
    let mut in_package_section = false;

    for line in diff.lines() {
        // Track which file we're in
        // Format: +++ b/path/to/Cargo.toml
        if line.starts_with("+++ b/") {
            let path = line.strip_prefix("+++ b/").unwrap_or("");
            if path.ends_with("Cargo.toml") {
                current_file = Some(path.to_string());
                in_package_section = false;
            } else {
                current_file = None;
            }
            continue;
        }

        // Skip if we're not in a Cargo.toml file
        let Some(ref cargo_path) = current_file else {
            continue;
        };

        // Track if we're in the [package] section
        if line.starts_with('+') || line.starts_with('-') || line.starts_with(' ') {
            let content = &line[1..];
            if content.trim() == "[package]" {
                in_package_section = true;
            } else if content.trim().starts_with('[') {
                in_package_section = false;
            }
        }

        // Look for added version lines in [package] section
        // Format: +version = "X.Y.Z"
        if in_package_section && line.starts_with('+') && !line.starts_with("+++") {
            let content = line.strip_prefix('+').unwrap_or("");
            if content.trim().starts_with("version") && content.contains('=') {
                // Found a version bump - extract crate name from path
                // Path format: path/to/crate/Cargo.toml
                let crate_dir = Path::new(cargo_path)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_default();

                // Find which workspace crate this path belongs to
                for (name, info) in &workspace.crates {
                    if info.path.to_string_lossy() == crate_dir {
                        if !bumped_crates.contains(name) {
                            bumped_crates.push(name.clone());
                        }
                        break;
                    }
                }
            }
        }
    }

    bumped_crates
}

/// Create a release plan by extracting bumped crates from git history
///
/// This is used by cargo-publish when the release branch has already been
/// prepared and merged. Instead of re-computing from dependency state (which
/// is incorrect after merge), we extract the actual bumped crates from the
/// release commit's diff.
pub(crate) fn create_release_plan_from_git(
    workspace: &Workspace,
    primary_crate: &str,
    release_commit_diff: &str,
) -> Result<ReleasePlan> {
    // Extract bumped crates from the diff
    let bumped_crates = extract_bumped_crates_from_diff(release_commit_diff, workspace);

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
            ReleaseReason::FirstRelease // Simplified - actual reason not needed for publish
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

    // Collect external git dependencies from all crates in the release set
    let external_deps = collect_external_git_deps(workspace, &release_set);

    Ok(ReleasePlan {
        primary_crate: primary_crate.to_string(),
        primary_version: primary_info.version.clone(),
        releases,
        repin_only: vec![],
        external_deps,
    })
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
    fn test_unpinned_dependent_not_released() {
        let workspace = fixtures::two_crates_unpinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases; crate-b has unpinned dep but is not released
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // crate-b should have a repin action instead
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
        assert_eq!(plan.repin_only[0].dependency, "crate-a");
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
    fn test_transitive_dependents_get_repin() {
        let workspace = fixtures::three_crates_transitive();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // crate-b depends on crate-a (unpinned), so gets repin
        // crate-c depends on crate-b (unpinned), but crate-b is not being released
        // so crate-c doesn't need repin for this release
        assert_eq!(plan.repin_only.len(), 1);
        assert_eq!(plan.repin_only[0].crate_name, "crate-b");
    }

    #[test]
    fn test_diamond_dependency_only_primary_releases() {
        let workspace = fixtures::diamond_dependency();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);
        assert_eq!(plan.releases[0].name, "crate-a");

        // B and C depend on A (unpinned), so they get repin actions
        // D depends on B and C, but B and C are not being released
        let repin_crates: HashSet<_> = plan
            .repin_only
            .iter()
            .map(|r| r.crate_name.as_str())
            .collect();
        assert!(repin_crates.contains("crate-b"));
        assert!(repin_crates.contains("crate-c"));
        assert!(!repin_crates.contains("crate-d")); // D's deps aren't being released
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
    fn test_repin_actions_for_dependents() {
        // When releasing a crate, dependents with unpinned deps get repin actions
        let workspace = fixtures::two_crates_unpinned();
        let plan = create_release_plan(&workspace, "crate-a").unwrap();

        // Only crate-a releases
        assert_eq!(plan.releases.len(), 1);

        // crate-b has unpinned dep to crate-a, so gets a repin action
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
    fn test_extract_bumped_crates_from_diff() {
        use crate::workspace::{CrateInfo, Workspace};

        // Create a workspace with two crates
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("main-crate", Version::new(0, 1, 0), "crates/main"),
                CrateInfo::new("proc-macro", Version::new(0, 1, 0), "crates/proc-macro"),
            ],
        );

        // Sample diff showing version bumps in both crates
        let diff = r#"diff --git a/crates/main/Cargo.toml b/crates/main/Cargo.toml
index abc123..def456 100644
--- a/crates/main/Cargo.toml
+++ b/crates/main/Cargo.toml
@@ -1,5 +1,5 @@
 [package]
 name = "main-crate"
-version = "0.0.0"
+version = "0.1.0"
 edition = "2024"

diff --git a/crates/proc-macro/Cargo.toml b/crates/proc-macro/Cargo.toml
index 111222..333444 100644
--- a/crates/proc-macro/Cargo.toml
+++ b/crates/proc-macro/Cargo.toml
@@ -1,5 +1,5 @@
 [package]
 name = "proc-macro"
-version = "0.0.0"
+version = "0.1.0"
 edition = "2024"
"#;

        let bumped = extract_bumped_crates_from_diff(diff, &workspace);

        assert_eq!(bumped.len(), 2);
        assert!(bumped.contains(&"main-crate".to_string()));
        assert!(bumped.contains(&"proc-macro".to_string()));
    }

    #[test]
    fn test_extract_bumped_crates_ignores_dependency_versions() {
        use crate::workspace::{CrateInfo, Workspace};

        // Create a workspace with one crate
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![CrateInfo::new(
                "my-crate",
                Version::new(0, 1, 0),
                "crates/my-crate",
            )],
        );

        // Diff showing version in [dependencies] section should be ignored
        let diff = r#"diff --git a/crates/my-crate/Cargo.toml b/crates/my-crate/Cargo.toml
index abc123..def456 100644
--- a/crates/my-crate/Cargo.toml
+++ b/crates/my-crate/Cargo.toml
@@ -1,8 +1,8 @@
 [package]
 name = "my-crate"
 version = "0.1.0"

 [dependencies]
-some-dep = "1.0.0"
+some-dep = { version = "2.0.0", registry = "test" }
"#;

        let bumped = extract_bumped_crates_from_diff(diff, &workspace);

        // Should not find any bumped crates (the version change is in dependencies, not package)
        assert!(bumped.is_empty());
    }

    #[test]
    fn test_create_release_plan_from_git() {
        use crate::workspace::{CrateInfo, DependencyState, Workspace};

        // Create a workspace with two crates - proc-macro depends on nothing,
        // main depends on proc-macro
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

        // Sample diff showing version bumps in both crates
        let diff = r#"diff --git a/crates/main/Cargo.toml b/crates/main/Cargo.toml
--- a/crates/main/Cargo.toml
+++ b/crates/main/Cargo.toml
@@ -1,5 +1,5 @@
 [package]
 name = "main-crate"
-version = "0.0.0"
+version = "0.1.0"
diff --git a/crates/proc-macro/Cargo.toml b/crates/proc-macro/Cargo.toml
--- a/crates/proc-macro/Cargo.toml
+++ b/crates/proc-macro/Cargo.toml
@@ -1,5 +1,5 @@
 [package]
 name = "proc-macro"
-version = "0.0.0"
+version = "0.1.0"
"#;

        let plan = create_release_plan_from_git(&workspace, "main-crate", diff).unwrap();

        // Should have both crates in the release plan
        assert_eq!(plan.releases.len(), 2);

        // Proc-macro should come first (dependency order)
        // Note: topological sort with pinned deps means they can be in any order
        let names: Vec<&str> = plan.releases.iter().map(|r| r.name.as_str()).collect();
        assert!(names.contains(&"main-crate"));
        assert!(names.contains(&"proc-macro"));
    }
}
