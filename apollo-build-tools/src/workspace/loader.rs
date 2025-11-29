//! Workspace loader - loads workspace state from disk

use super::{Commit, CrateInfo, DependencyState, Workspace};
use crate::commits::{CommitValidator, ConventionalCommit};
use cargo_metadata::{Dependency, Metadata, MetadataCommand};
use miette::{IntoDiagnostic, Result};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Loads workspace state from disk
struct WorkspaceLoader {
    workspace_root: std::path::PathBuf,
}

impl WorkspaceLoader {
    /// Create a new loader for the given workspace root
    fn new(workspace_root: &Path) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
        }
    }

    /// Load the workspace
    fn load(&self) -> Result<Workspace> {
        let metadata = MetadataCommand::new()
            .manifest_path(self.workspace_root.join("Cargo.toml"))
            .no_deps()  // Don't resolve dependencies - avoids network calls for git deps
            .exec()
            .into_diagnostic()?;

        let repository = self.get_repository_url(&metadata)?;
        let workspace_members = self.get_workspace_members(&metadata);
        let commit_validator = CommitValidator::new(&self.workspace_root).ok();

        let mut crates = Vec::new();

        for member_id in &metadata.workspace_members {
            let package = metadata
                .packages
                .iter()
                .find(|p| &p.id == member_id)
                .expect("Workspace member not found in packages");

            let crate_path = package
                .manifest_path
                .parent()
                .expect("Package has no parent path")
                .as_std_path()
                .strip_prefix(&self.workspace_root)
                .unwrap_or(package.manifest_path.parent().unwrap().as_std_path())
                .to_path_buf();

            // Parse internal dependencies using cargo_metadata
            let internal_deps =
                self.parse_internal_dependencies(&package.dependencies, &workspace_members);

            // Get commits since last tag
            let last_tag = commit_validator
                .as_ref()
                .and_then(|v| v.get_last_tag(&package.name).ok().flatten());

            let commits_since_tag = if let Some(ref validator) = commit_validator {
                let crate_path_str = crate_path.to_str();
                self.get_commits_for_crate(validator, &package.name, crate_path_str, &last_tag)?
            } else {
                Vec::new()
            };

            let version = Version::parse(&package.version.to_string()).into_diagnostic()?;

            // Check if this crate produces a binary
            let is_binary = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| matches!(k, cargo_metadata::TargetKind::Bin))
            });

            crates.push(CrateInfo {
                name: package.name.clone(),
                version,
                path: crate_path,
                internal_deps,
                commits_since_tag,
                last_tag,
                is_binary,
            });
        }

        Ok(Workspace::from_crates(repository, crates))
    }

    /// Get the repository URL from workspace metadata
    fn get_repository_url(&self, metadata: &Metadata) -> Result<String> {
        // Try to get from workspace metadata first
        if let Some(workspace_meta) = metadata.workspace_metadata.get("release") {
            if let Some(repo) = workspace_meta.get("repository") {
                if let Some(repo_str) = repo.as_str() {
                    return Ok(repo_str.to_string());
                }
            }
        }

        // Fall back to reading from root Cargo.toml
        let root_toml_path = self.workspace_root.join("Cargo.toml");
        let content = std::fs::read_to_string(&root_toml_path).into_diagnostic()?;
        let doc: toml::Value = toml::from_str(&content).into_diagnostic()?;

        // Try workspace.metadata.release.repository
        if let Some(workspace) = doc.get("workspace") {
            if let Some(meta) = workspace.get("metadata") {
                if let Some(release) = meta.get("release") {
                    if let Some(repo) = release.get("repository") {
                        if let Some(repo_str) = repo.as_str() {
                            return Ok(repo_str.to_string());
                        }
                    }
                }
            }
        }

        // Default for this workspace
        Ok("https://github.com/apollographql/apollo-platform-rs".to_string())
    }

    /// Get set of workspace member names
    fn get_workspace_members(&self, metadata: &Metadata) -> HashSet<String> {
        metadata
            .workspace_members
            .iter()
            .filter_map(|id| metadata.packages.iter().find(|p| &p.id == id))
            .map(|p| p.name.clone())
            .collect()
    }

    /// Parse internal dependencies from cargo_metadata
    fn parse_internal_dependencies(
        &self,
        dependencies: &[Dependency],
        workspace_members: &HashSet<String>,
    ) -> HashMap<String, DependencyState> {
        let mut deps = HashMap::new();

        for dep in dependencies {
            // Only track workspace members
            if !workspace_members.contains(&dep.name) {
                continue;
            }

            // Skip dev-dependencies - they don't affect release ordering
            if dep.kind == cargo_metadata::DependencyKind::Development {
                continue;
            }

            // Determine state from cargo_metadata:
            // - path is Some => path dependency => Unpinned
            // - source contains "git+" with "?tag=" => git+tag => Pinned
            // - otherwise => Unpinned (we'll need to check manually for edge cases)
            let state = self.determine_dependency_state(dep);
            deps.insert(dep.name.clone(), state);
        }

        deps
    }

    /// Determine if a dependency is pinned or unpinned from cargo_metadata
    fn determine_dependency_state(&self, dep: &Dependency) -> DependencyState {
        // Path dependency = unpinned
        if dep.path.is_some() {
            return DependencyState::Unpinned;
        }

        // Check source for git+tag pattern
        // Source format: "git+https://github.com/org/repo?tag=crate-v1.0.0#commit"
        if let Some(ref source) = dep.source {
            if source.starts_with("git+") {
                if let Some(tag_start) = source.find("?tag=") {
                    let after_tag = &source[tag_start + 5..];
                    // Tag ends at # (commit hash) or end of string
                    let tag = if let Some(hash_pos) = after_tag.find('#') {
                        &after_tag[..hash_pos]
                    } else {
                        after_tag
                    };
                    return DependencyState::Pinned {
                        tag: tag.to_string(),
                    };
                }
            }
        }

        // Default to unpinned
        DependencyState::Unpinned
    }

    /// Get commits for a crate since its last tag
    fn get_commits_for_crate(
        &self,
        validator: &CommitValidator,
        crate_name: &str,
        crate_path: Option<&str>,
        last_tag: &Option<String>,
    ) -> Result<Vec<Commit>> {
        let conventional_commits =
            validator.get_crate_commits(crate_name, crate_path, last_tag.as_deref())?;

        Ok(conventional_commits
            .into_iter()
            .map(|c| self.convert_commit(c))
            .collect())
    }

    /// Convert a ConventionalCommit to our Commit type
    fn convert_commit(&self, c: ConventionalCommit) -> Commit {
        let bump_type = c.bump_level();
        Commit {
            hash: c.hash,
            message: format!(
                "{}{}:{} {}",
                c.commit_type,
                c.scope.map(|s| format!("({s})")).unwrap_or_default(),
                if c.breaking { "!" } else { "" },
                c.description
            ),
            bump_type,
            breaking: c.breaking,
        }
    }
}

/// Extension trait for loading workspace
impl Workspace {
    /// Load workspace from the given root directory
    pub fn load(workspace_root: &Path) -> Result<Self> {
        WorkspaceLoader::new(workspace_root).load()
    }
}

#[cfg(test)]
mod tests {
    /// Test helper to parse git source and extract tag
    fn parse_git_tag(source: &str) -> Option<String> {
        if source.starts_with("git+") {
            if let Some(tag_start) = source.find("?tag=") {
                let after_tag = &source[tag_start + 5..];
                let tag = if let Some(hash_pos) = after_tag.find('#') {
                    &after_tag[..hash_pos]
                } else {
                    after_tag
                };
                return Some(tag.to_string());
            }
        }
        None
    }

    #[test]
    fn test_parse_git_tag_with_commit() {
        let source = "git+https://github.com/test/repo?tag=crate-v0.1.0#abc123def";
        assert_eq!(parse_git_tag(source), Some("crate-v0.1.0".to_string()));
    }

    #[test]
    fn test_parse_git_tag_without_commit() {
        let source = "git+https://github.com/test/repo?tag=my-crate-v2.0.0";
        assert_eq!(parse_git_tag(source), Some("my-crate-v2.0.0".to_string()));
    }

    #[test]
    fn test_parse_git_no_tag() {
        let source = "git+https://github.com/test/repo?branch=main#abc123";
        assert_eq!(parse_git_tag(source), None);
    }

    #[test]
    fn test_parse_registry_source() {
        let source = "registry+https://github.com/rust-lang/crates.io-index";
        assert_eq!(parse_git_tag(source), None);
    }
}
