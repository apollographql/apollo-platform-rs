//! Publish external git dependencies to private registry
//!
//! This command clones an external git repository, updates versions to a prerelease
//! format, and publishes to the private registry. Useful for dependencies that need
//! changes not yet released upstream.

use crate::services::{Context, FileOps};
use crate::workspace::ExternalGitDep;
use clap::Args;
use colored::Colorize;
use miette::{IntoDiagnostic, Result, bail};
use semver::{Prerelease, Version};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Publish external git dependencies to private registry
///
/// Clones a git repository at a specific commit and publishes specified crates
/// to the private registry with commit-based prerelease versions.
///
/// Version format: `<base-version>-apollo.<short-commit>`
/// Example: `0.0.7-apollo.001b7092`
#[derive(Args)]
pub(crate) struct PublishExternalCmd {
    /// Git repository URL
    #[arg(long)]
    git: String,

    /// Git commit hash to checkout
    #[arg(long)]
    commit: String,

    /// Crate names to publish (comma-separated, in dependency order)
    #[arg(long, value_delimiter = ',')]
    crates: Vec<String>,

    /// Base version for the prerelease (e.g., 0.0.7)
    #[arg(long)]
    base_version: Version,

    /// Registry name to publish to
    #[arg(long, env = "CARGO_REGISTRY_NAME")]
    registry: String,

    /// Dry-run mode: show what would happen without publishing
    #[arg(long)]
    dry_run: bool,
}

impl PublishExternalCmd {
    pub(crate) fn run(&self, ctx: &Context) -> Result<()> {
        let short_commit = &self.commit[..8.min(self.commit.len())];

        println!(
            "{}",
            format!("Publishing external crates from {}", self.git).bold()
        );
        println!("  Commit: {}", self.commit.cyan());
        println!("  Base version: {}", self.base_version);
        println!("  Registry: {}", self.registry.cyan());
        println!("  Crates: {}", self.crates.join(", "));
        println!();

        if self.dry_run {
            println!(
                "{}",
                "[dry-run] Preview mode - no changes will be made".yellow()
            );
            println!();
        }

        // Check if this version already exists in the registry
        let new_version = build_version(&self.base_version, short_commit)?;
        if self.version_exists(ctx, &new_version)? {
            println!(
                "{}",
                format!(
                    "Version {} already exists in registry, skipping publish",
                    new_version
                )
                .yellow()
            );
            return Ok(());
        }

        // Clone repository to temp directory
        let temp_dir = create_temp_dir()?;
        let repo_path = &temp_dir;

        println!("{}", "Cloning repository...".dimmed());
        clone_repo(&self.git, repo_path)?;

        println!("{}", "Checking out commit...".dimmed());
        checkout_commit(repo_path, &self.commit)?;

        println!();
        println!("Generated version: {}", new_version.to_string().green());
        println!();

        // Publish each crate in order
        for crate_name in &self.crates {
            self.publish_crate(ctx, repo_path, crate_name, &new_version)?;
        }

        println!();
        if self.dry_run {
            println!("{}", "[dry-run] No crates were published.".yellow());
        } else {
            println!(
                "{}",
                "External crates published successfully!".green().bold()
            );
        }

        println!();
        println!("Update your Cargo.toml dependencies to:");
        for crate_name in &self.crates {
            // Use exact version requirement (=) to ensure this specific prerelease is used
            println!(
                r#"  {} = {{ version = "={}", registry = "{}" }}"#,
                crate_name, new_version, self.registry
            );
        }

        Ok(())
    }

    fn version_exists(&self, ctx: &Context, version: &Version) -> Result<bool> {
        let first_crate = self
            .crates
            .first()
            .ok_or_else(|| miette::miette!("No crates specified"))?;

        let versions = ctx.cargo.search(first_crate, &self.registry)?;
        let version_str = version.to_string();
        Ok(versions.iter().any(|v| v == &version_str))
    }

    fn publish_crate(
        &self,
        ctx: &Context,
        repo_path: &Path,
        crate_name: &str,
        new_version: &Version,
    ) -> Result<()> {
        println!("Publishing {} v{}...", crate_name.cyan(), new_version);

        // Find the crate directory
        let crate_path = find_crate_path(repo_path, crate_name, &*ctx.fs)?;

        // Update Cargo.toml version
        update_crate_version(&crate_path, new_version, &*ctx.fs)?;

        // Update workspace dependencies if any
        self.update_workspace_deps(&crate_path, new_version, &*ctx.fs)?;

        if self.dry_run {
            println!(
                "  {} Would publish {} v{}",
                "[dry-run]".yellow(),
                crate_name,
                new_version
            );
            return Ok(());
        }

        // Publish to registry
        let manifest_path = crate_path.join("Cargo.toml");
        ctx.cargo
            .publish_at_path(&manifest_path, &self.registry, false)?;

        println!("  {} Published successfully", "✓".green());
        Ok(())
    }

    fn update_workspace_deps(
        &self,
        crate_path: &Path,
        new_version: &Version,
        fs: &dyn FileOps,
    ) -> Result<()> {
        let cargo_toml = crate_path.join("Cargo.toml");
        let content = fs.read(&cargo_toml)?;
        let mut doc = content
            .parse::<toml_edit::DocumentMut>()
            .into_diagnostic()?;

        // Update any dependencies that match our crates list
        for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
                for crate_name in &self.crates {
                    if let Some(dep) = deps.get_mut(crate_name) {
                        if let Some(table) = dep.as_table_like_mut() {
                            // Update version in table-style dependency
                            table.insert(
                                "version",
                                toml_edit::Item::Value(toml_edit::Value::from(
                                    new_version.to_string(),
                                )),
                            );
                            // Add registry so cargo knows where to find the dep
                            table.insert(
                                "registry",
                                toml_edit::Item::Value(toml_edit::Value::from(
                                    self.registry.as_str(),
                                )),
                            );
                        } else if dep.is_str() {
                            // Convert simple string dep to table with version and registry
                            let mut table = toml_edit::InlineTable::new();
                            table.insert("version", new_version.to_string().into());
                            table.insert("registry", self.registry.as_str().into());
                            *dep = toml_edit::Item::Value(toml_edit::Value::InlineTable(table));
                        }
                    }
                }
            }
        }

        fs.write(&cargo_toml, &doc.to_string())?;
        Ok(())
    }
}

// ============================================================================
// Helper functions
// ============================================================================

/// Clone a git repository to the target directory
fn clone_repo(url: &str, target: &Path) -> Result<()> {
    let output = Command::new("git")
        .args(["clone", "--depth", "1", "--no-checkout", url])
        .arg(target)
        .output()
        .into_diagnostic()?;

    if !output.status.success() {
        bail!(
            "Failed to clone repository: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(())
}

/// Checkout a specific commit in the repository
fn checkout_commit(repo_path: &Path, commit: &str) -> Result<()> {
    // Fetch the specific commit (needed because we did shallow clone)
    let fetch = Command::new("git")
        .args(["fetch", "--depth", "1", "origin", commit])
        .current_dir(repo_path)
        .output()
        .into_diagnostic()?;

    if !fetch.status.success() {
        bail!(
            "Failed to fetch commit: {}",
            String::from_utf8_lossy(&fetch.stderr)
        );
    }

    // Checkout the commit
    let checkout = Command::new("git")
        .args(["checkout", commit])
        .current_dir(repo_path)
        .output()
        .into_diagnostic()?;

    if !checkout.status.success() {
        bail!(
            "Failed to checkout commit: {}",
            String::from_utf8_lossy(&checkout.stderr)
        );
    }
    Ok(())
}

/// Create a unique temporary directory
fn create_temp_dir() -> Result<PathBuf> {
    let base = std::env::temp_dir();
    let unique_name = format!("apollo-publish-external-{}", std::process::id());
    let path = base.join(unique_name);

    if path.exists() {
        std::fs::remove_dir_all(&path).into_diagnostic()?;
    }
    std::fs::create_dir_all(&path).into_diagnostic()?;

    Ok(path)
}

/// Build a version with prerelease suffix based on commit hash
pub(crate) fn build_version(base: &Version, short_commit: &str) -> Result<Version> {
    let mut version = base.clone();
    let prerelease_str = format!("apollo.{}", short_commit);
    version.pre = Prerelease::new(&prerelease_str).into_diagnostic()?;
    Ok(version)
}

/// Publish an external git dependency to the registry
///
/// This is the programmatic entry point for publishing external dependencies.
/// Returns the version that was published (or would be published in dry-run mode).
pub(crate) fn publish_external_dependency(
    ctx: &Context,
    dep: &ExternalGitDep,
    registry: &str,
    dry_run: bool,
) -> Result<Version> {
    let short_commit = dep.short_commit();

    println!(
        "{}",
        format!("Publishing external crate: {}", dep.name).bold()
    );
    println!("  Git: {}", dep.git_url.dimmed());
    println!("  Commit: {}", dep.commit.cyan());
    println!("  Base version: {}", dep.base_version);
    println!("  Registry: {}", registry.cyan());
    println!();

    // Build the version
    let new_version = build_version(&dep.base_version, short_commit)?;

    if dry_run {
        println!(
            "  {} Would publish {} v{}",
            "[dry-run]".yellow(),
            dep.name,
            new_version
        );
        return Ok(new_version);
    }

    // Clone and publish
    let temp_dir = create_temp_dir()?;
    clone_repo(&dep.git_url, &temp_dir)?;
    checkout_commit(&temp_dir, &dep.commit)?;

    // Sort crates by internal dependencies (dependencies before dependents)
    let sorted_crates = sort_crates_by_deps(&temp_dir, &dep.crates, &*ctx.fs)?;

    // Publish each crate in dependency order
    for crate_name in &sorted_crates {
        let crate_path = find_crate_path(&temp_dir, crate_name, &*ctx.fs)?;
        update_crate_version(&crate_path, &new_version, &*ctx.fs)?;

        // Update any internal deps to the new version and registry
        update_internal_deps(
            &crate_path,
            &sorted_crates,
            &new_version,
            registry,
            &*ctx.fs,
        )?;

        let manifest_path = crate_path.join("Cargo.toml");
        match ctx.cargo.publish_at_path(&manifest_path, registry, false) {
            Ok(()) => {
                println!(
                    "  {} Published {} v{}",
                    "✓".green(),
                    crate_name,
                    new_version
                );
            }
            Err(e) => {
                let err_str = e.to_string();
                if err_str.contains("already exists") {
                    println!(
                        "  {} {} v{} already published",
                        "✓".green(),
                        crate_name,
                        new_version
                    );
                } else {
                    return Err(e);
                }
            }
        }
    }

    Ok(new_version)
}

/// Sort crates by internal dependencies (dependencies before dependents)
///
/// Uses Kahn's algorithm for topological sort. If crate A depends on crate B,
/// B will come before A in the result.
fn sort_crates_by_deps(
    repo_path: &Path,
    crates: &[String],
    fs: &dyn FileOps,
) -> Result<Vec<String>> {
    use std::collections::{HashMap, HashSet, VecDeque};

    let crate_set: HashSet<_> = crates.iter().cloned().collect();

    // Build adjacency list: for each crate, find which crates it depends on
    let mut in_degree: HashMap<String, usize> = HashMap::new();
    let mut dependents: HashMap<String, Vec<String>> = HashMap::new();

    for crate_name in crates {
        in_degree.insert(crate_name.clone(), 0);
        dependents.insert(crate_name.clone(), Vec::new());
    }

    for crate_name in crates {
        let crate_path = match find_crate_path(repo_path, crate_name, fs) {
            Ok(p) => p,
            Err(_) => continue,
        };

        let cargo_toml = crate_path.join("Cargo.toml");
        let content = match fs.read(&cargo_toml) {
            Ok(c) => c,
            Err(_) => continue,
        };

        let doc = match content.parse::<toml_edit::DocumentMut>() {
            Ok(d) => d,
            Err(_) => continue,
        };

        // Check dependencies for other crates in our set
        for table_name in ["dependencies", "build-dependencies"] {
            if let Some(deps) = doc.get(table_name).and_then(|t| t.as_table()) {
                for (dep_name, _) in deps {
                    if crate_set.contains(dep_name) && dep_name != crate_name {
                        // crate_name depends on dep_name
                        *in_degree.get_mut(crate_name).unwrap() += 1;
                        dependents
                            .get_mut(dep_name)
                            .unwrap()
                            .push(crate_name.clone());
                    }
                }
            }
        }
    }

    // Kahn's algorithm - start with crates that have no dependencies
    let mut zero_degree: Vec<_> = in_degree
        .iter()
        .filter(|(_, deg)| **deg == 0)
        .map(|(name, _)| name.clone())
        .collect();

    // Sort for determinism
    zero_degree.sort();
    let mut queue: VecDeque<_> = zero_degree.into_iter().collect();

    let mut result = Vec::new();

    while let Some(current) = queue.pop_front() {
        result.push(current.clone());

        if let Some(deps) = dependents.get(&current) {
            for dependent in deps {
                if let Some(deg) = in_degree.get_mut(dependent) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push_back(dependent.clone());
                    }
                }
            }
        }
    }

    // If we couldn't sort all crates, there might be a cycle - return original order
    if result.len() != crates.len() {
        Ok(crates.to_vec())
    } else {
        Ok(result)
    }
}

/// Update internal dependencies within a published set to use the new version
///
/// Also adds the registry field and removes path field so the dependency
/// resolves from the registry instead of locally.
fn update_internal_deps(
    crate_path: &Path,
    crates: &[String],
    new_version: &Version,
    registry: &str,
    fs: &dyn FileOps,
) -> Result<()> {
    let cargo_toml = crate_path.join("Cargo.toml");
    let content = fs.read(&cargo_toml)?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;

    // Only update dependencies and build-dependencies, not dev-dependencies
    // Dev-deps aren't needed for publishing and may have circular references
    for table_name in ["dependencies", "build-dependencies"] {
        if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
            for crate_name in crates {
                // Try both hyphenated and underscored versions of the name
                let underscore_name = crate_name.replace('-', "_");
                let names_to_try = [crate_name.as_str(), underscore_name.as_str()];

                for name in names_to_try {
                    if let Some(dep) = deps.get_mut(name) {
                        if let Some(table) = dep.as_table_like_mut() {
                            // Remove path/workspace - we're publishing to registry
                            table.remove("path");
                            table.remove("workspace");
                            // Update version
                            table.insert(
                                "version",
                                toml_edit::Item::Value(toml_edit::Value::from(
                                    new_version.to_string(),
                                )),
                            );
                            // Add registry so cargo knows where to find the dep
                            table.insert(
                                "registry",
                                toml_edit::Item::Value(toml_edit::Value::from(registry)),
                            );
                        } else if dep.is_str() {
                            // Convert simple string dep to table with version and registry
                            let mut table = toml_edit::InlineTable::new();
                            table.insert("version", new_version.to_string().into());
                            table.insert("registry", registry.into());
                            *dep = toml_edit::Item::Value(toml_edit::Value::InlineTable(table));
                        }
                        break; // Found it, no need to try other name variants
                    }
                }
            }
        }
    }

    fs.write(&cargo_toml, &doc.to_string())?;
    Ok(())
}

/// Find the path to a crate within the repository
fn find_crate_path(repo_path: &Path, crate_name: &str, fs: &dyn FileOps) -> Result<PathBuf> {
    // Common patterns: crate_name/, crates/crate_name/, packages/crate_name/
    let candidates = [
        repo_path.join(crate_name),
        repo_path.join("crates").join(crate_name),
        repo_path.join("packages").join(crate_name),
        repo_path.join(crate_name.replace('-', "_")),
    ];

    for candidate in &candidates {
        if fs.exists(&candidate.join("Cargo.toml")) {
            return Ok(candidate.clone());
        }
    }

    // Try to find via workspace Cargo.toml
    let workspace_toml = repo_path.join("Cargo.toml");
    if fs.exists(&workspace_toml) {
        let content = fs.read(&workspace_toml)?;
        if let Ok(doc) = content.parse::<toml_edit::DocumentMut>()
            && let Some(members) = doc
                .get("workspace")
                .and_then(|w| w.get("members"))
                .and_then(|m| m.as_array())
        {
            for member in members {
                if let Some(member_str) = member.as_str() {
                    let member_path = repo_path.join(member_str);
                    let member_toml = member_path.join("Cargo.toml");
                    if fs.exists(&member_toml) {
                        let member_content = fs.read(&member_toml)?;
                        if member_content.contains(&format!("name = \"{}\"", crate_name)) {
                            return Ok(member_path);
                        }
                    }
                }
            }
        }
    }

    bail!("Could not find crate '{}' in repository", crate_name);
}

/// Update the version in a crate's Cargo.toml
fn update_crate_version(crate_path: &Path, new_version: &Version, fs: &dyn FileOps) -> Result<()> {
    let cargo_toml = crate_path.join("Cargo.toml");
    let content = fs.read(&cargo_toml)?;
    let mut doc = content
        .parse::<toml_edit::DocumentMut>()
        .into_diagnostic()?;

    doc["package"]["version"] = toml_edit::value(new_version.to_string());

    fs.write(&cargo_toml, &doc.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };

    fn test_context(cargo: FakeCargoOps, fs: FakeFileOps) -> Context {
        Context::test_with_all_fakes(
            FakeGitOps::new(),
            cargo,
            FakeGithubOps::new(),
            fs,
            FakeMetadataOps::new(),
            FakeSemverOps::new(),
        )
    }

    #[test]
    fn test_build_version() {
        let base = Version::new(0, 0, 7);
        let version = build_version(&base, "abc12345").unwrap();
        assert_eq!(version.to_string(), "0.0.7-apollo.abc12345");
    }

    #[test]
    fn test_build_version_different_base() {
        let base = Version::new(1, 2, 3);
        let version = build_version(&base, "deadbeef").unwrap();
        assert_eq!(version.to_string(), "1.2.3-apollo.deadbeef");
    }

    #[test]
    fn test_version_exists_not_found() {
        let cargo = FakeCargoOps::new();
        let ctx = test_context(cargo, FakeFileOps::new());

        let cmd = PublishExternalCmd {
            git: "https://example.com/repo".to_string(),
            commit: "abc12345".to_string(),
            crates: vec!["test-crate".to_string()],
            base_version: Version::new(0, 0, 7),
            registry: "test-registry".to_string(),
            dry_run: true,
        };

        let version = build_version(&Version::new(0, 0, 7), "abc12345").unwrap();
        assert!(!cmd.version_exists(&ctx, &version).unwrap());
    }

    #[test]
    fn test_version_exists_found() {
        let cargo = FakeCargoOps::new()
            .with_search_results("test-crate", vec!["0.0.7-apollo.abc12345".to_string()]);
        let ctx = test_context(cargo, FakeFileOps::new());

        let cmd = PublishExternalCmd {
            git: "https://example.com/repo".to_string(),
            commit: "abc12345".to_string(),
            crates: vec!["test-crate".to_string()],
            base_version: Version::new(0, 0, 7),
            registry: "test-registry".to_string(),
            dry_run: true,
        };

        let version = build_version(&Version::new(0, 0, 7), "abc12345").unwrap();
        assert!(cmd.version_exists(&ctx, &version).unwrap());
    }

    #[test]
    fn test_update_crate_version() {
        let fs = FakeFileOps::with_files([(
            "/repo/test-crate/Cargo.toml",
            r#"[package]
name = "test-crate"
version = "0.0.6"
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        update_crate_version(Path::new("/repo/test-crate"), &new_version, &fs).unwrap();

        let result = fs.get(Path::new("/repo/test-crate/Cargo.toml")).unwrap();
        assert!(result.contains(r#"version = "0.0.7-apollo.abc12345""#));
    }

    #[test]
    fn test_update_internal_deps_removes_workspace() {
        let fs = FakeFileOps::with_files([(
            "/repo/saphyr/Cargo.toml",
            r#"[package]
name = "saphyr"
version = "0.0.7"

[dependencies]
saphyr-parser = { workspace = true }
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        update_internal_deps(
            Path::new("/repo/saphyr"),
            &["saphyr-parser".to_string()],
            &new_version,
            "my-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(Path::new("/repo/saphyr/Cargo.toml")).unwrap();
        assert!(
            !result.contains("workspace"),
            "workspace should be removed: {}",
            result
        );
        assert!(
            result.contains(r#"version = "0.0.7-apollo.abc12345""#),
            "version should be added: {}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-registry""#),
            "registry should be added: {}",
            result
        );
    }

    #[test]
    fn test_update_internal_deps_removes_path() {
        let fs = FakeFileOps::with_files([(
            "/repo/saphyr/Cargo.toml",
            r#"[package]
name = "saphyr"
version = "0.0.7"

[dependencies]
saphyr-parser = { path = "../parser" }
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        update_internal_deps(
            Path::new("/repo/saphyr"),
            &["saphyr-parser".to_string()],
            &new_version,
            "my-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(Path::new("/repo/saphyr/Cargo.toml")).unwrap();
        assert!(
            !result.contains("path"),
            "path should be removed: {}",
            result
        );
        assert!(
            result.contains(r#"version = "0.0.7-apollo.abc12345""#),
            "version should be added: {}",
            result
        );
        assert!(
            result.contains(r#"registry = "my-registry""#),
            "registry should be added: {}",
            result
        );
    }

    #[test]
    fn test_update_internal_deps_skips_dev_dependencies() {
        let fs = FakeFileOps::with_files([(
            "/repo/parser/Cargo.toml",
            r#"[package]
name = "saphyr-parser"
version = "0.0.7"

[dev-dependencies]
saphyr = { workspace = true }
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        update_internal_deps(
            Path::new("/repo/parser"),
            &["saphyr".to_string()],
            &new_version,
            "my-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(Path::new("/repo/parser/Cargo.toml")).unwrap();
        // Dev dependencies should NOT be modified
        assert!(
            result.contains("workspace = true"),
            "dev-dependencies should not be modified: {}",
            result
        );
        assert!(
            !result.contains("my-registry"),
            "registry should not be added to dev-deps: {}",
            result
        );
    }

    #[test]
    fn test_update_internal_deps_handles_underscored_names() {
        let fs = FakeFileOps::with_files([(
            "/repo/saphyr/Cargo.toml",
            r#"[package]
name = "saphyr"
version = "0.0.7"

[dependencies]
saphyr_parser = { workspace = true }
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        // Pass hyphenated name, but TOML has underscored name
        update_internal_deps(
            Path::new("/repo/saphyr"),
            &["saphyr-parser".to_string()],
            &new_version,
            "my-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(Path::new("/repo/saphyr/Cargo.toml")).unwrap();
        assert!(
            !result.contains("workspace"),
            "workspace should be removed: {}",
            result
        );
        assert!(
            result.contains(r#"version = "0.0.7-apollo.abc12345""#),
            "version should be added: {}",
            result
        );
    }

    #[test]
    fn test_update_internal_deps_preserves_other_fields() {
        let fs = FakeFileOps::with_files([(
            "/repo/saphyr/Cargo.toml",
            r#"[package]
name = "saphyr"
version = "0.0.7"

[dependencies]
saphyr-parser = { workspace = true, features = ["std"] }
"#,
        )]);

        let new_version = Version::parse("0.0.7-apollo.abc12345").unwrap();
        update_internal_deps(
            Path::new("/repo/saphyr"),
            &["saphyr-parser".to_string()],
            &new_version,
            "my-registry",
            &fs,
        )
        .unwrap();

        let result = fs.get(Path::new("/repo/saphyr/Cargo.toml")).unwrap();
        assert!(
            result.contains("features"),
            "features should be preserved: {}",
            result
        );
        assert!(
            result.contains(r#""std""#),
            "feature value should be preserved: {}",
            result
        );
    }

    #[test]
    fn test_sort_crates_by_deps_simple() {
        // saphyr depends on saphyr-parser
        let fs = FakeFileOps::with_files([
            (
                "/repo/saphyr/Cargo.toml",
                r#"[package]
name = "saphyr"

[dependencies]
saphyr-parser = { path = "../parser" }
"#,
            ),
            (
                "/repo/parser/Cargo.toml",
                r#"[package]
name = "saphyr-parser"
"#,
            ),
        ]);

        let result = sort_crates_by_deps(
            Path::new("/repo"),
            &["saphyr".to_string(), "saphyr-parser".to_string()],
            &fs,
        )
        .unwrap();

        // saphyr-parser should come first (it's a dependency)
        assert_eq!(result, vec!["saphyr-parser", "saphyr"]);
    }

    #[test]
    fn test_sort_crates_by_deps_no_internal_deps() {
        let fs = FakeFileOps::with_files([
            (
                "/repo/crate-a/Cargo.toml",
                r#"[package]
name = "crate-a"
"#,
            ),
            (
                "/repo/crate-b/Cargo.toml",
                r#"[package]
name = "crate-b"
"#,
            ),
        ]);

        let result = sort_crates_by_deps(
            Path::new("/repo"),
            &["crate-b".to_string(), "crate-a".to_string()],
            &fs,
        )
        .unwrap();

        // With no deps, should be sorted alphabetically (deterministic)
        assert_eq!(result, vec!["crate-a", "crate-b"]);
    }
}
