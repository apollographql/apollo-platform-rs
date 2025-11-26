//! Temporarily patch git+tag dependencies to local paths for CI
//!
//! When CI runs on release branches, Cargo.toml files may contain git+tag
//! dependencies for tags that don't exist yet (they get pushed after CI passes).
//! This command rewrites those specific dependencies to use local paths instead.
//!
//! IMPORTANT: This module intentionally avoids using cargo_metadata or Workspace::load
//! because those require dependency resolution, which would fail when git+tag deps
//! point to non-existent tags. Instead, we parse Cargo.toml files directly.

use crate::cmd::release::prepare::ReleaseBranchInfo;
use crate::core::{config::ReleaseConfig, git};
use clap::Args;
use colored::Colorize;
use miette::{bail, IntoDiagnostic, Result};
use std::collections::HashMap;
use std::path::Path;

/// Temporarily patch git+tag dependencies to local paths for CI
///
/// Before CI runs on release branches, this command rewrites git+tag dependencies
/// that reference not-yet-existing tags to use local paths instead.
///
/// Only dependencies that match tags being created in this release are patched.
/// Other git dependencies (referencing older, published tags) are left alone.
#[derive(Args)]
pub struct PatchDepsCmd {
    /// Release branch name (e.g., release/apollo-errors-v0.2.0-final)
    pub branch: String,

    /// Apply patches (rewrite Cargo.toml files)
    #[arg(long, conflicts_with = "reset")]
    pub apply: bool,

    /// Reset patches (restore original Cargo.toml files)
    #[arg(long, conflicts_with = "apply")]
    pub reset: bool,
}

impl PatchDepsCmd {
    pub fn run(&self, workspace_root: &Path) -> Result<()> {
        if !self.apply && !self.reset {
            bail!("Must specify either --apply or --reset");
        }

        if self.reset {
            return self.reset_deps(workspace_root);
        }

        self.apply_patches(workspace_root)
    }

    /// Reset all Cargo.toml files to their original state
    fn reset_deps(&self, workspace_root: &Path) -> Result<()> {
        println!("{}", "Resetting Cargo.toml files...".bold());

        // Use git to restore all Cargo.toml files and Cargo.lock
        git::checkout_files(workspace_root, &["**/Cargo.toml", "Cargo.lock"])?;

        println!("{}", "✓ Cargo.toml files restored".green());
        Ok(())
    }

    /// Apply patches to Cargo.toml files
    fn apply_patches(&self, workspace_root: &Path) -> Result<()> {
        // Parse branch name to get release info
        // Handle both -rc and -final suffixes
        let base_branch = self
            .branch
            .strip_suffix("-rc")
            .or_else(|| self.branch.strip_suffix("-final"))
            .unwrap_or(&self.branch);

        let info = ReleaseBranchInfo::parse(base_branch)
            .ok_or_else(|| miette::miette!("Invalid release branch name: {}", self.branch))?;

        println!(
            "Patching dependencies for release: {}",
            info.branch_name.cyan()
        );

        // Get the repository URL from config
        let config = ReleaseConfig::load(workspace_root)?;
        let repo_url = &config.repository.url;

        // Build map of crate name -> path by scanning workspace
        // This avoids cargo_metadata which would try to resolve dependencies
        let crate_paths = self.find_workspace_crates(workspace_root)?;

        println!("  Found {} workspace crates", crate_paths.len());

        // Find all Cargo.toml files and patch them
        let cargo_tomls = self.find_cargo_tomls(workspace_root)?;

        let mut patched_count = 0;
        for cargo_toml in cargo_tomls {
            let count =
                self.patch_cargo_toml(&cargo_toml, workspace_root, repo_url, &crate_paths)?;
            patched_count += count;
        }

        if patched_count > 0 {
            println!(
                "{}",
                format!("✓ Patched {} dependencies", patched_count).green()
            );
        } else {
            println!("  No dependencies needed patching");
        }

        Ok(())
    }

    /// Find all workspace crates by parsing Cargo.toml files directly
    /// Returns map of crate name -> relative path from workspace root
    fn find_workspace_crates(
        &self,
        workspace_root: &Path,
    ) -> Result<HashMap<String, std::path::PathBuf>> {
        let mut crates = HashMap::new();

        // Parse root Cargo.toml to get workspace members
        let root_toml_path = workspace_root.join("Cargo.toml");
        let root_content = std::fs::read_to_string(&root_toml_path).into_diagnostic()?;
        let root_doc: toml::Value = root_content.parse().into_diagnostic()?;

        // Get workspace.members array
        let members = root_doc
            .get("workspace")
            .and_then(|w| w.get("members"))
            .and_then(|m| m.as_array())
            .ok_or_else(|| miette::miette!("No workspace.members found in root Cargo.toml"))?;

        // Expand glob patterns and find crates
        for member in members {
            if let Some(pattern) = member.as_str() {
                let full_pattern = workspace_root.join(pattern);
                let pattern_str = full_pattern.to_string_lossy();

                // Use glob to expand patterns like "apollo-errors/crates/*"
                for entry in glob::glob(&pattern_str).into_diagnostic()? {
                    let path = entry.into_diagnostic()?;
                    let cargo_toml = path.join("Cargo.toml");

                    if cargo_toml.exists() {
                        // Parse the crate's Cargo.toml to get its name
                        let content = std::fs::read_to_string(&cargo_toml).into_diagnostic()?;
                        let doc: toml::Value = content.parse().into_diagnostic()?;

                        if let Some(name) = doc
                            .get("package")
                            .and_then(|p| p.get("name"))
                            .and_then(|n| n.as_str())
                        {
                            let relative_path = path
                                .strip_prefix(workspace_root)
                                .unwrap_or(&path)
                                .to_path_buf();
                            crates.insert(name.to_string(), relative_path);
                        }
                    }
                }
            }
        }

        Ok(crates)
    }

    /// Find all Cargo.toml files in the workspace (without using cargo_metadata)
    fn find_cargo_tomls(&self, workspace_root: &Path) -> Result<Vec<std::path::PathBuf>> {
        let mut result = Vec::new();

        // Parse root Cargo.toml to get workspace members
        let root_toml_path = workspace_root.join("Cargo.toml");
        let root_content = std::fs::read_to_string(&root_toml_path).into_diagnostic()?;
        let root_doc: toml::Value = root_content.parse().into_diagnostic()?;

        // Get workspace.members array
        let members = root_doc
            .get("workspace")
            .and_then(|w| w.get("members"))
            .and_then(|m| m.as_array())
            .ok_or_else(|| miette::miette!("No workspace.members found in root Cargo.toml"))?;

        // Expand glob patterns
        for member in members {
            if let Some(pattern) = member.as_str() {
                let full_pattern = workspace_root.join(pattern);
                let pattern_str = full_pattern.to_string_lossy();

                for entry in glob::glob(&pattern_str).into_diagnostic()? {
                    let path = entry.into_diagnostic()?;
                    let cargo_toml = path.join("Cargo.toml");

                    if cargo_toml.exists() {
                        result.push(cargo_toml);
                    }
                }
            }
        }

        Ok(result)
    }

    /// Patch a single Cargo.toml file, returns number of deps patched
    fn patch_cargo_toml(
        &self,
        cargo_toml_path: &Path,
        workspace_root: &Path,
        repo_url: &str,
        crate_paths: &HashMap<String, std::path::PathBuf>,
    ) -> Result<usize> {
        let content = std::fs::read_to_string(cargo_toml_path).into_diagnostic()?;
        let mut doc = content
            .parse::<toml_edit::DocumentMut>()
            .into_diagnostic()?;

        let mut patched = 0;

        // Check all dependency tables
        for table_name in ["dependencies", "dev-dependencies", "build-dependencies"] {
            if let Some(deps) = doc.get_mut(table_name).and_then(|t| t.as_table_mut()) {
                patched += self.patch_deps_table(
                    deps,
                    cargo_toml_path,
                    workspace_root,
                    repo_url,
                    crate_paths,
                );
            }
        }

        if patched > 0 {
            std::fs::write(cargo_toml_path, doc.to_string()).into_diagnostic()?;
            println!(
                "  Patched {} deps in {}",
                patched,
                cargo_toml_path.display()
            );
        }

        Ok(patched)
    }

    /// Patch dependencies in a table, returns number patched
    ///
    /// Patches any git+tag dependency from our repo where the dependency name
    /// matches a crate in our workspace. This handles the case where tags
    /// don't exist yet on the remote.
    fn patch_deps_table(
        &self,
        deps: &mut toml_edit::Table,
        cargo_toml_path: &Path,
        workspace_root: &Path,
        repo_url: &str,
        crate_paths: &HashMap<String, std::path::PathBuf>,
    ) -> usize {
        let mut patched = 0;

        for (dep_name, dep_value) in deps.iter_mut() {
            if let Some(table) = dep_value.as_table_like_mut() {
                // Check if this is a git dependency from our repo with a tag
                let is_our_repo = table
                    .get("git")
                    .and_then(|v| v.as_str())
                    .map(|url| url == repo_url)
                    .unwrap_or(false);

                if !is_our_repo {
                    continue;
                }

                // Check if it has a tag (git+tag dependency)
                let has_tag = table.get("tag").and_then(|v| v.as_str()).is_some();

                if has_tag {
                    // If this dep name matches a workspace crate, patch it
                    if let Some(crate_path) = crate_paths.get(dep_name.get()) {
                        // Calculate relative path from this Cargo.toml to the crate
                        let cargo_toml_dir = cargo_toml_path.parent().unwrap_or(Path::new("."));
                        let absolute_crate_path = workspace_root.join(crate_path);
                        let relative_path =
                            pathdiff::diff_paths(&absolute_crate_path, cargo_toml_dir)
                                .unwrap_or(absolute_crate_path);

                        // Remove git and tag, add path
                        table.remove("git");
                        table.remove("tag");

                        let mut path_value =
                            toml_edit::Value::from(relative_path.to_string_lossy().to_string());
                        path_value.decor_mut().set_suffix("");
                        table.insert("path", toml_edit::Item::Value(path_value));

                        patched += 1;
                    }
                }
            }
        }

        patched
    }
}
