use crate::commits::BumpLevel;
use crate::services::FileOps;
use miette::{IntoDiagnostic, Result};
use semver::{Prerelease, Version};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Resolved publish configuration with associated data
#[derive(Debug, Clone)]
pub(crate) enum ResolvedPublish {
    /// Crates.io format: `{ version = "1.0.0" }`
    CratesIo,
    /// Private registry format: `{ version = "1.0.0", registry = "name" }`
    Registry { name: String },
}

// ============================================================================
// Cargo.toml modification helpers
// ============================================================================

/// Modify a Cargo.toml file with a processing function
fn with_cargo_toml<F>(cargo_toml_path: &Path, fs: &dyn FileOps, processor: F) -> Result<()>
where
    F: FnOnce(&mut toml_edit::DocumentMut),
{
    let content = fs.read(cargo_toml_path)?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;
    processor(&mut doc);
    fs.write(cargo_toml_path, &doc.to_string())?;
    Ok(())
}

/// Process all dependency tables (dependencies, dev-dependencies, build-dependencies)
fn for_each_dep_table<F>(doc: &mut toml_edit::DocumentMut, mut processor: F)
where
    F: FnMut(&mut toml_edit::Table),
{
    for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            processor(deps);
        }
    }
}

/// Create a toml_edit Value without trailing whitespace decoration
fn clean_value(s: &str) -> toml_edit::Value {
    let mut value = toml_edit::Value::from(s.to_string());
    value.decor_mut().set_suffix("");
    value
}

// ============================================================================
// Public API
// ============================================================================

/// Update the version in a Cargo.toml file
pub(crate) fn update_cargo_toml_version(
    cargo_toml_path: &Path,
    new_version: &Version,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        doc["package"]["version"] = toml_edit::value(new_version.to_string());
    })
}

/// Normalize internal dependencies to use workspace inheritance
///
/// This is called during release to gradually migrate dependencies to the ideal state:
/// - Convert `path = "..."` dependencies to `workspace = true`
/// - Remove local `version` overrides (version is defined in workspace root)
/// - Remove local `registry` overrides (registry is defined in workspace root)
/// - Preserve other attributes like `optional`, `features`, `default-features`
///
/// A crate's dependency on itself (typically a dev-dependency enabling test-only features) is left
/// untouched: inheriting the workspace version would make `cargo publish` look up the version
/// being published on the registry, which cannot succeed.
///
/// The workspace root should be updated first via `update_workspace_dependency_version()`
/// to ensure the version is defined there.
///
/// Over time, this normalizes all internal dependencies to:
/// ```toml
/// my-dep = { workspace = true }
/// # or with attributes:
/// my-dep = { workspace = true, optional = true }
/// ```
pub(crate) fn normalize_internal_dependencies(
    cargo_toml_path: &Path,
    internal_crates: &HashSet<String>,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        let package_name = doc
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(|name| name.as_str())
            .map(str::to_owned);
        for_each_dep_table(doc, |deps| {
            for crate_name in internal_crates {
                if package_name.as_deref() == Some(crate_name.as_str()) {
                    continue;
                }
                if let Some(dep) = deps.get_mut(crate_name)
                    && let Some(table) = dep.as_table_like_mut()
                    && (table.contains_key("path") || table.contains_key("workspace"))
                {
                    // Convert to workspace dependency
                    table.remove("path");
                    table.insert(
                        "workspace",
                        toml_edit::Item::Value(toml_edit::Value::from(true)),
                    );

                    // Remove version and registry (these come from workspace root)
                    table.remove("version");
                    table.remove("registry");

                    // Keep: optional, features, default-features, package, etc.
                }
            }
        });
    })
}

/// Update external git dependencies to use registry versions
///
/// This is called after external git dependencies have been published to the registry.
/// It converts git dependencies like:
///   `saphyr = { git = "https://...", rev = "abc123", version = "0.0.6" }`
/// To registry dependencies like:
///   `saphyr = { version = "=0.0.7-apollo.abc12345", registry = "my-registry" }`
pub(crate) fn update_git_deps_to_registry(
    cargo_toml_path: &Path,
    published_versions: &HashMap<String, Version>,
    registry_name: &str,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(cargo_toml_path, fs, |doc| {
        for_each_dep_table(doc, |deps| {
            for (dep_name, published_version) in published_versions {
                // Try both hyphenated and underscored versions of the name
                // Cargo.toml may use either format
                let underscore_name = dep_name.replace('-', "_");
                let names_to_try = [dep_name.as_str(), underscore_name.as_str()];

                for name in names_to_try {
                    if let Some(dep) = deps.get_mut(name)
                        && let Some(table) = dep.as_table_like_mut()
                        && table.contains_key("git")
                    {
                        // Remove git-related keys
                        table.remove("git");
                        table.remove("rev");
                        table.remove("branch");
                        table.remove("tag");

                        // Set exact version requirement
                        let exact_version = format!("={}", published_version);
                        table.insert(
                            "version",
                            toml_edit::Item::Value(clean_value(&exact_version)),
                        );

                        // Add registry
                        table.insert(
                            "registry",
                            toml_edit::Item::Value(clean_value(registry_name)),
                        );

                        break; // Found it, no need to try other name variants
                    }
                }
            }
        });
    })
}

/// Update or create a workspace dependency in the root Cargo.toml
///
/// This is called when releasing a crate to update (or create) the entry
/// in [workspace.dependencies]. Crates using `workspace = true` will inherit
/// the version from here.
///
/// If the entry doesn't exist, it will be created with the given path and version.
/// If it exists, only the version (and registry) will be updated.
pub(crate) fn update_workspace_dependency_version(
    workspace_toml: &Path,
    crate_name: &str,
    crate_path: &str,
    new_version: &Version,
    publish: Option<&ResolvedPublish>,
    fs: &dyn FileOps,
) -> Result<()> {
    with_cargo_toml(workspace_toml, fs, |doc| {
        // Ensure [workspace.dependencies] exists
        if doc.get("workspace").is_none() {
            doc["workspace"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        let workspace = doc["workspace"].as_table_mut().unwrap();
        if workspace.get("dependencies").is_none() {
            workspace["dependencies"] = toml_edit::Item::Table(toml_edit::Table::new());
        }
        let deps = workspace["dependencies"].as_table_mut().unwrap();

        if let Some(dep) = deps.get_mut(crate_name)
            && let Some(table) = dep.as_table_like_mut()
        {
            // Entry exists - update version
            table.insert(
                "version",
                toml_edit::Item::Value(clean_value(&new_version.to_string())),
            );

            match publish {
                Some(ResolvedPublish::Registry { name }) => {
                    table.insert("registry", toml_edit::Item::Value(clean_value(name)));
                }
                Some(ResolvedPublish::CratesIo) => {
                    // crates.io rejects manifests that reference private registries
                    table.remove("registry");
                }
                None => {}
            }
        } else {
            // Entry doesn't exist - create it
            let mut table = toml_edit::InlineTable::new();
            table.insert("path", clean_value(crate_path));
            table.insert("version", clean_value(&new_version.to_string()));

            if let Some(ResolvedPublish::Registry { name }) = publish {
                table.insert("registry", clean_value(name));
            }

            deps.insert(
                crate_name,
                toml_edit::Item::Value(toml_edit::Value::InlineTable(table)),
            );
        }
    })
}

/// Calculate the next version based on current version and bump level.
///
/// For pre-1.0.0 versions, follows the semver convention where breaking changes
/// bump the minor version (not major), since major version zero is for initial
/// development where "anything may change at any time."
pub(crate) fn bump_version(current: &Version, level: BumpLevel) -> Version {
    match level {
        BumpLevel::Major => {
            if current.major == 0 {
                // Pre-1.0.0: breaking changes bump minor version
                Version::new(0, current.minor + 1, 0)
            } else {
                Version::new(current.major + 1, 0, 0)
            }
        }
        BumpLevel::Minor => Version::new(current.major, current.minor + 1, 0),
        BumpLevel::Patch => Version::new(current.major, current.minor, current.patch + 1),
        BumpLevel::None => current.clone(),
    }
}

/// Returns whether `new` is caret-compatible with `current` (i.e. a default
/// `^current` dependency requirement resolves `new`).
///
/// For pre-1.0.0 crates this means the minor component must be unchanged
/// (only the patch component may move); at 1.0.0 and above the major
/// component must be unchanged. This is Cargo's own compatibility rule, not
/// the plain SemVer spec's "anything may change" stance on 0.x versions.
pub(crate) fn is_semver_compatible(current: &Version, new: &Version) -> bool {
    if current.major == 0 {
        new.major == 0 && new.minor == current.minor
    } else {
        new.major == current.major
    }
}

/// Generate a tag name for a crate version
pub(crate) fn tag_name(crate_name: &str, version: &Version) -> String {
    format!("{crate_name}@{version}")
}

/// Create an RC version from a base version
/// e.g., 0.1.0 -> 0.1.0-rc.1
pub(crate) fn make_rc_version(base: &Version, rc_number: u32) -> Version {
    let mut rc = base.clone();
    rc.pre = Prerelease::new(&format!("rc.{}", rc_number)).unwrap();
    rc
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::FakeFileOps;
    use std::path::PathBuf;

    fn cargo_toml_path() -> PathBuf {
        PathBuf::from("/workspace/Cargo.toml")
    }

    #[test]
    fn test_is_semver_compatible_pre1_patch_is_compatible() {
        assert!(is_semver_compatible(
            &Version::new(0, 3, 0),
            &Version::new(0, 3, 1)
        ));
    }

    #[test]
    fn test_is_semver_compatible_pre1_minor_is_incompatible() {
        assert!(!is_semver_compatible(
            &Version::new(0, 3, 0),
            &Version::new(0, 4, 0)
        ));
    }

    #[test]
    fn test_is_semver_compatible_pre1_to_1_0_is_incompatible() {
        assert!(!is_semver_compatible(
            &Version::new(0, 9, 0),
            &Version::new(1, 0, 0)
        ));
    }

    #[test]
    fn test_is_semver_compatible_post1_minor_is_compatible() {
        assert!(is_semver_compatible(
            &Version::new(1, 2, 0),
            &Version::new(1, 3, 0)
        ));
    }

    #[test]
    fn test_is_semver_compatible_post1_major_is_incompatible() {
        assert!(!is_semver_compatible(
            &Version::new(1, 2, 0),
            &Version::new(2, 0, 0)
        ));
    }

    #[test]
    fn test_update_cargo_toml_version_existing() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"
edition = "2021"
"#,
        )]);

        update_cargo_toml_version(&cargo_toml_path(), &Version::new(2, 0, 0), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "2.0.0""#),
            "Version should be updated. Got:\n{}",
            result
        );
        assert!(
            !result.contains(r#"version = "0.1.0""#),
            "Old version should be replaced. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_cargo_toml_version_missing() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
edition = "2021"

[dependencies]
something = "1.0"
"#,
        )]);

        update_cargo_toml_version(&cargo_toml_path(), &Version::new(1, 0, 0), &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "1.0.0""#),
            "Version should be added. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_bump_patch() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Patch), Version::new(1, 2, 4));
    }

    #[test]
    fn test_bump_minor() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Minor), Version::new(1, 3, 0));
    }

    #[test]
    fn test_bump_major() {
        let v = Version::new(1, 2, 3);
        assert_eq!(bump_version(&v, BumpLevel::Major), Version::new(2, 0, 0));
    }

    #[test]
    fn test_bump_major_pre_1_0_bumps_minor() {
        // Pre-1.0.0: breaking changes bump minor, not major
        let v = Version::new(0, 2, 1);
        assert_eq!(bump_version(&v, BumpLevel::Major), Version::new(0, 3, 0));
    }

    #[test]
    fn test_tag_name() {
        let v = Version::new(1, 2, 3);
        assert_eq!(tag_name("apollo-cache", &v), "apollo-cache@1.2.3");
    }

    #[test]
    fn test_make_rc_version() {
        let v = Version::new(0, 1, 0);
        let rc = make_rc_version(&v, 1);
        assert_eq!(rc.to_string(), "0.1.0-rc.1");

        let rc2 = make_rc_version(&v, 5);
        assert_eq!(rc2.to_string(), "0.1.0-rc.5");
    }

    #[test]
    fn test_normalize_converts_path_to_workspace() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-errors-core = { path = "../apollo-errors-core", version = "0.2.0" }
apollo-errors-derive = { path = "../apollo-errors-derive" }
external-crate = "1.0"
"#,
        )]);

        let internal_crates: HashSet<String> = ["apollo-errors-core", "apollo-errors-derive"]
            .into_iter()
            .map(String::from)
            .collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify path is removed and workspace = true is added
        assert!(
            !result.contains("path ="),
            "Path should be removed. Got:\n{}",
            result
        );
        assert_eq!(
            result.matches("workspace = true").count(),
            2,
            "Both deps should have workspace = true. Got:\n{}",
            result
        );

        // Verify dependency version is removed (package version 0.1.0 should remain)
        assert!(
            !result.contains(r#"version = "0.2.0""#),
            "Dependency version should be removed. Got:\n{}",
            result
        );

        // Verify external crate is untouched
        assert!(
            result.contains(r#"external-crate = "1.0""#),
            "External crate should be untouched. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_normalize_removes_version_from_workspace_dep() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
apollo-redaction = { workspace = true, version = "0.0.2", optional = true }
external-crate = "1.0"

[dev-dependencies]
apollo-redaction = { workspace = true, version = "0.0.2" }
"#,
        )]);

        let internal_crates: HashSet<String> =
            ["apollo-redaction"].into_iter().map(String::from).collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify version is removed from both deps
        assert!(
            !result.contains(r#"version = "0.0.2""#),
            "Version should be removed. Got:\n{}",
            result
        );

        // Verify workspace = true is preserved
        assert_eq!(
            result.matches("workspace = true").count(),
            2,
            "Both deps should still have workspace = true. Got:\n{}",
            result
        );

        // Verify optional is preserved
        assert!(
            result.contains("optional = true"),
            "Optional should be preserved. Got:\n{}",
            result
        );

        // Verify external crate is untouched
        assert!(
            result.contains(r#"external-crate = "1.0""#),
            "External crate should be untouched. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_normalize_preserves_attributes() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
my-crate = { path = "../my-crate", version = "0.2.0", optional = true, default-features = false, features = ["foo"] }
"#,
        )]);

        let internal_crates: HashSet<String> = ["my-crate"].into_iter().map(String::from).collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify workspace = true is added, path/version removed
        assert!(
            result.contains("workspace = true"),
            "Should have workspace = true. Got:\n{}",
            result
        );
        assert!(
            !result.contains("path ="),
            "Path should be removed. Got:\n{}",
            result
        );
        assert!(
            !result.contains(r#"version = "0.2.0""#),
            "Dependency version should be removed. Got:\n{}",
            result
        );

        // Verify attributes are preserved
        assert!(
            result.contains("optional = true"),
            "Optional should be preserved. Got:\n{}",
            result
        );
        assert!(
            result.contains("default-features = false"),
            "default-features should be preserved. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"features = ["foo"]"#),
            "Features should be preserved. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_normalize_ignores_external_deps() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
internal-crate = { path = "../internal-crate", version = "0.1.0" }
external-crate = { version = "1.0", features = ["foo"] }
serde = "1.0"
"#,
        )]);

        // Only internal-crate is in the set
        let internal_crates: HashSet<String> =
            ["internal-crate"].into_iter().map(String::from).collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Internal crate should be normalized
        assert!(
            result.contains("internal-crate = { workspace = true }"),
            "Internal crate should be normalized. Got:\n{}",
            result
        );

        // External crates should be unchanged
        assert!(
            result.contains(r#"external-crate = { version = "1.0", features = ["foo"] }"#),
            "External crate with table should be unchanged. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"serde = "1.0""#),
            "External crate with string should be unchanged. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_normalize_handles_all_dep_sections() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
my-lib = { path = "../my-lib", version = "0.2.0" }

[dev-dependencies]
my-test-utils = { path = "../my-test-utils", version = "0.3.0" }

[build-dependencies]
my-build-tool = { path = "../my-build-tool", version = "0.4.0" }
"#,
        )]);

        let internal_crates: HashSet<String> = ["my-lib", "my-test-utils", "my-build-tool"]
            .into_iter()
            .map(String::from)
            .collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // All sections should be normalized
        assert_eq!(
            result.matches("workspace = true").count(),
            3,
            "All three deps should have workspace = true. Got:\n{}",
            result
        );
        assert!(
            !result.contains("path ="),
            "No path should remain. Got:\n{}",
            result
        );
        // Check that dependency versions are removed (use distinct versions to avoid matching package version)
        assert!(
            !result.contains(r#"version = "0.2.0""#)
                && !result.contains(r#"version = "0.3.0""#)
                && !result.contains(r#"version = "0.4.0""#),
            "Dependency versions should be removed. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_normalize_leaves_self_dev_dependency_path_only() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "my-lib"
version = "0.1.0"

[dependencies]
my-other-lib = { path = "../my-other-lib" }

[dev-dependencies]
my-lib = { path = ".", features = ["test-only"] }
"#,
        )]);

        let internal_crates: HashSet<String> = ["my-lib", "my-other-lib"]
            .into_iter()
            .map(String::from)
            .collect();

        normalize_internal_dependencies(&cargo_toml_path(), &internal_crates, &fs).unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        assert!(
            result.contains(r#"my-lib = { path = ".", features = ["test-only"] }"#),
            "Self dev-dependency should stay path-only. Got:\n{}",
            result
        );
        assert!(
            result.contains("my-other-lib = { workspace = true }"),
            "Other internal deps should still be normalized. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_preserves_existing_attributes() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
my-crate = { path = "crates/my-crate", default-features = false, features = ["std"] }
"#,
        )]);

        update_workspace_dependency_version(
            &cargo_toml_path(),
            "my-crate",
            "crates/my-crate",
            &Version::new(1, 0, 0),
            None,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Version should be added
        assert!(
            result.contains(r#"version = "1.0.0""#),
            "Version should be added. Got:\n{}",
            result
        );

        // Existing attributes should be preserved
        assert!(
            result.contains("default-features = false"),
            "default-features should be preserved. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"features = ["std"]"#),
            "features should be preserved. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_git_deps_to_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
other-crate = "1.0"
"#,
        )]);

        let mut published_versions = HashMap::new();
        published_versions.insert(
            "saphyr".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Verify git and rev are removed
        assert!(
            !result.contains("git ="),
            "git should be removed. Got:\n{}",
            result
        );
        assert!(
            !result.contains("rev ="),
            "rev should be removed. Got:\n{}",
            result
        );

        // Verify exact version is set
        assert!(
            result.contains(r#"version = "=0.0.7-apollo.001b7092""#),
            "Exact version should be set. Got:\n{}",
            result
        );

        // Verify registry is added
        assert!(
            result.contains(r#"registry = "my-private-registry""#),
            "Registry should be added. Got:\n{}",
            result
        );

        // Verify other-crate is untouched
        assert!(
            result.contains(r#"other-crate = "1.0""#),
            "Other crate should be untouched. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_git_deps_to_registry_multiple_crates() {
        // Test that multiple crates from the same git repo are all converted
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
saphyr-parser = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
"#,
        )]);

        let mut published_versions = HashMap::new();
        // Both crates should be in the map
        published_versions.insert(
            "saphyr".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );
        published_versions.insert(
            "saphyr-parser".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Both saphyr and saphyr-parser should be converted
        assert!(
            !result.contains("git ="),
            "All git deps should be converted. Got:\n{}",
            result
        );
        assert!(
            result
                .matches(r#"version = "=0.0.7-apollo.001b7092""#)
                .count()
                == 2,
            "Both crates should have the new version. Got:\n{}",
            result
        );
        assert!(
            result
                .matches(r#"registry = "my-private-registry""#)
                .count()
                == 2,
            "Both crates should have the registry. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_git_deps_to_registry_underscore_name() {
        // Test that underscore-named deps in Cargo.toml are found with hyphenated map keys
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.1.0"

[dependencies]
saphyr_parser = { git = "https://github.com/saphyr-rs/saphyr", rev = "001b7092", version = "0.0.6" }
"#,
        )]);

        let mut published_versions = HashMap::new();
        // Map has hyphenated name, but Cargo.toml has underscored name
        published_versions.insert(
            "saphyr-parser".to_string(),
            Version::parse("0.0.7-apollo.001b7092").unwrap(),
        );

        update_git_deps_to_registry(
            &cargo_toml_path(),
            &published_versions,
            "my-private-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();

        // Should be converted despite name format mismatch
        assert!(
            !result.contains("git ="),
            "git should be removed. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"version = "=0.0.7-apollo.001b7092""#),
            "Version should be updated. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-private-registry""#),
            "Registry should be added. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
apollo-redaction = { path = "apollo-redaction/crates/apollo-redaction" }
"#,
        )]);

        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            None,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "0.0.3""#),
            "Version should be added. Got:\n{}",
            result
        );
        assert!(
            result.contains("path ="),
            "Path should still be present. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version_with_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
apollo-redaction = { path = "apollo-redaction/crates/apollo-redaction" }
"#,
        )]);

        let publish = ResolvedPublish::Registry {
            name: "my-registry".to_string(),
        };

        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            Some(&publish),
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "0.0.3""#),
            "Version should be added. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-registry""#),
            "Registry should be added. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version_strips_registry_for_crates_io() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
apollo-redaction = { path = "apollo-redaction/crates/apollo-redaction", registry = "apollographql-apollo-platform" }
"#,
        )]);

        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            Some(&ResolvedPublish::CratesIo),
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "0.0.3""#),
            "version should be updated. Got:\n{}",
            result
        );
        assert!(
            !result.contains("registry"),
            "registry field should be stripped for crates-io. Got:\n{}",
            result
        );
        assert!(
            result.contains("path ="),
            "path should still be present. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version_updates_existing() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
apollo-redaction = { path = "apollo-redaction/crates/apollo-redaction", version = "0.0.2" }
"#,
        )]);

        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            None,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains(r#"version = "0.0.3""#),
            "Version should be updated. Got:\n{}",
            result
        );
        assert!(
            !result.contains(r#"version = "0.0.2""#),
            "Old version should be replaced. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version_creates_missing_entry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]

[workspace.dependencies]
other-crate = { path = "other-crate" }
"#,
        )]);

        // Should create entry when crate doesn't exist in workspace deps
        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            None,
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        // Should have the new entry
        assert!(
            result.contains("apollo-redaction"),
            "Should add new crate entry. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"version = "0.0.3""#),
            "Should have version. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"path = "apollo-redaction/crates/apollo-redaction""#),
            "Should have path. Got:\n{}",
            result
        );
    }

    #[test]
    fn test_update_workspace_dependency_version_creates_missing_entry_with_registry() {
        let fs = FakeFileOps::with_files([(
            "/workspace/Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/*"]
"#,
        )]);

        let publish = ResolvedPublish::Registry {
            name: "my-registry".to_string(),
        };

        // Should create [workspace.dependencies] section and entry
        update_workspace_dependency_version(
            &cargo_toml_path(),
            "apollo-redaction",
            "apollo-redaction/crates/apollo-redaction",
            &Version::new(0, 0, 3),
            Some(&publish),
            &fs,
        )
        .unwrap();

        let result = fs.get(&cargo_toml_path()).unwrap();
        assert!(
            result.contains("[workspace.dependencies]"),
            "Should create dependencies section. Got:\n{}",
            result
        );
        assert!(
            result.contains("apollo-redaction"),
            "Should add new crate entry. Got:\n{}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-registry""#),
            "Should have registry. Got:\n{}",
            result
        );
    }
}
