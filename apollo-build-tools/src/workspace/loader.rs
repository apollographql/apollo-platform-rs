//! Workspace loader - loads workspace state from disk

use super::{Commit, CrateInfo, DependencyState, ExternalGitDep, Workspace};
use crate::commits::ConventionalCommit;
use crate::services::{Context, FileOps, GitOps};
use cargo_metadata::{Dependency, Metadata, MetadataCommand};
use miette::{IntoDiagnostic, Result};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Loads workspace state from disk
struct WorkspaceLoader<'a> {
    workspace_root: std::path::PathBuf,
    fs: &'a dyn FileOps,
    git: Option<&'a dyn GitOps>,
}

impl<'a> WorkspaceLoader<'a> {
    /// Create a new loader for the given workspace root
    fn new(workspace_root: &Path, fs: &'a dyn FileOps) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            fs,
            git: None,
        }
    }

    /// Create a new loader with GitOps for commit information
    fn with_git(workspace_root: &Path, fs: &'a dyn FileOps, git: &'a dyn GitOps) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            fs,
            git: Some(git),
        }
    }

    /// Load the workspace
    fn load(&self) -> Result<Workspace> {
        let metadata = MetadataCommand::new()
            .manifest_path(self.workspace_root.join("Cargo.toml"))
            .no_deps() // Don't resolve dependencies - avoids network calls for git deps
            .exec()
            .into_diagnostic()?;

        let repository = self.get_repository_url(&metadata)?;
        let workspace_members = self.get_workspace_members(&metadata);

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

            // Parse external git dependencies that may need publishing
            let external_git_deps =
                self.parse_external_git_dependencies(&package.dependencies, &workspace_members);

            // Get commits since last tag (only if GitOps is available)
            let (last_tag, commits_since_tag) = if let Some(git) = self.git {
                let pattern = format!("{}@*", package.name);
                let last_tag = git
                    .tags_sorted(&pattern)
                    .ok()
                    .and_then(|tags| tags.into_iter().next());
                let crate_path_str = crate_path.to_str();
                let commits =
                    self.get_commits_for_crate(git, &package.name, crate_path_str, &last_tag)?;
                (last_tag, commits)
            } else {
                (None, Vec::new())
            };

            let version = Version::parse(&package.version.to_string()).into_diagnostic()?;

            // Check if this crate produces a binary
            let is_binary = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| matches!(k, cargo_metadata::TargetKind::Bin))
            });

            // Check if this crate is a proc macro
            let is_proc_macro = package.targets.iter().any(|t| {
                t.kind
                    .iter()
                    .any(|k| matches!(k, cargo_metadata::TargetKind::ProcMacro))
            });

            crates.push(CrateInfo {
                name: package.name.clone(),
                version,
                path: crate_path,
                internal_deps,
                external_git_deps,
                commits_since_tag,
                last_tag,
                is_binary,
                is_proc_macro,
            });
        }

        Ok(Workspace::from_crates(repository, crates))
    }

    /// Get the repository URL from workspace metadata
    fn get_repository_url(&self, metadata: &Metadata) -> Result<String> {
        // Try to get from workspace metadata first
        if let Some(workspace_meta) = metadata.workspace_metadata.get("release")
            && let Some(repo) = workspace_meta.get("repository")
            && let Some(repo_str) = repo.as_str()
        {
            return Ok(repo_str.to_string());
        }

        // Fall back to reading from root Cargo.toml
        let root_toml_path = self.workspace_root.join("Cargo.toml");
        let content = self.fs.read(&root_toml_path)?;
        let doc: toml::Value = toml::from_str(&content).into_diagnostic()?;

        // Try workspace.metadata.release.repository
        if let Some(workspace) = doc.get("workspace")
            && let Some(meta) = workspace.get("metadata")
            && let Some(release) = meta.get("release")
            && let Some(repo) = release.get("repository")
            && let Some(repo_str) = repo.as_str()
        {
            return Ok(repo_str.to_string());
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

    /// Parse external git dependencies from cargo_metadata
    ///
    /// External git dependencies are those that use git references but are NOT
    /// workspace members. These may need to be published to a registry before
    /// the crate can be published.
    fn parse_external_git_dependencies(
        &self,
        dependencies: &[Dependency],
        workspace_members: &HashSet<String>,
    ) -> Vec<ExternalGitDep> {
        let mut deps = Vec::new();

        for dep in dependencies {
            // Only look at non-workspace members
            if workspace_members.contains(&dep.name) {
                continue;
            }

            // Skip dev-dependencies
            if dep.kind == cargo_metadata::DependencyKind::Development {
                continue;
            }

            // Check if this is a git dependency with a rev/commit
            if let Some(ref source) = dep.source
                && source.starts_with("git+")
            {
                // Extract git URL and commit from source
                // Source format: "git+https://github.com/org/repo?rev=abc123#commit"
                // or: "git+https://github.com/org/repo?branch=main#commit"
                if let Some(git_dep) = self.parse_git_source(&dep.name, source, &dep.req) {
                    deps.push(git_dep);
                }
            }
        }

        deps
    }

    /// Parse a git source string into an ExternalGitDep
    ///
    /// Source format examples (with --no-deps, no #commit suffix):
    /// - `git+https://github.com/org/repo?rev=abc123`
    /// - `git+https://github.com/org/repo?branch=main`
    /// - `git+https://github.com/org/repo?tag=v1.0.0`
    ///
    /// With full resolution (Cargo.lock style):
    /// - `git+https://github.com/org/repo?rev=abc123#fullcommit`
    fn parse_git_source(
        &self,
        name: &str,
        source: &str,
        version_req: &semver::VersionReq,
    ) -> Option<ExternalGitDep> {
        // Strip "git+" prefix
        let url_part = source.strip_prefix("git+")?;

        // Extract commit hash (after #) if present, otherwise extract from ?rev= parameter
        let (url_with_params, commit) = if let Some((url, commit)) = url_part.rsplit_once('#') {
            (url, commit.to_string())
        } else {
            // No #commit suffix - extract rev from URL parameters
            let commit = self.extract_rev_from_url(url_part)?;
            (url_part, commit)
        };

        // Extract base URL (before ?)
        let git_url = url_with_params.split('?').next()?.to_string();

        // Parse version requirement to get a base version
        // If version is like "0.0.6", use the next minor as base
        let base_version = self.extract_base_version(version_req);

        Some(ExternalGitDep {
            name: name.to_string(),
            git_url,
            commit,
            base_version,
            // For now, assume single crate - could be expanded later
            crates: vec![name.to_string()],
        })
    }

    /// Extract the rev/commit from URL parameters like ?rev=abc123
    fn extract_rev_from_url(&self, url: &str) -> Option<String> {
        // Look for ?rev= parameter
        if let Some(rev_start) = url.find("?rev=").or_else(|| url.find("&rev=")) {
            let after_rev = &url[rev_start + 5..];
            // Rev ends at & or end of string
            let rev = if let Some(amp_pos) = after_rev.find('&') {
                &after_rev[..amp_pos]
            } else {
                after_rev
            };
            if !rev.is_empty() {
                return Some(rev.to_string());
            }
        }
        None
    }

    /// Extract a base version from a version requirement
    ///
    /// If the requirement is "0.0.6", we'll use "0.0.7" as the base version
    /// for the prerelease (since we're publishing a commit after 0.0.6).
    fn extract_base_version(&self, req: &semver::VersionReq) -> semver::Version {
        // Try to parse a simple version from the requirement
        // Common patterns: "^0.0.6", "0.0.6", ">=0.0.6"
        let req_str = req.to_string();

        // Strip common prefixes
        let version_str = req_str
            .trim_start_matches('^')
            .trim_start_matches('~')
            .trim_start_matches(">=")
            .trim_start_matches('>')
            .trim_start_matches("<=")
            .trim_start_matches('<')
            .trim_start_matches('=')
            .trim();

        // Try to parse as version
        if let Ok(mut version) = semver::Version::parse(version_str) {
            // Bump patch version since we're at a commit after this release
            version.patch += 1;
            version
        } else {
            // Fallback to 0.1.0
            semver::Version::new(0, 1, 0)
        }
    }

    /// Determine if a dependency is pinned or unpinned from cargo_metadata
    ///
    /// A dependency is pinned if it has a specific version requirement, even if
    /// it also has a path for local development. For example:
    /// - `{ path = "../foo" }` → Unpinned (no version)
    /// - `{ path = "../foo", version = "0.2.1", registry = "..." }` → Pinned
    fn determine_dependency_state(&self, dep: &Dependency) -> DependencyState {
        // Path dependency - check if it has a specific version (pinned) or not (unpinned)
        if dep.path.is_some() {
            let req_str = dep.req.to_string();
            // If there's a specific version requirement (not "*"), it's pinned
            if req_str != "*" {
                let tag = format!("{}@{}", dep.name, req_str);
                return DependencyState::Pinned { tag };
            }
            return DependencyState::Unpinned;
        }

        // Check source for git+tag pattern
        // Source format: "git+https://github.com/org/repo?tag=crate@1.0.0#commit"
        if let Some(ref source) = dep.source
            && source.starts_with("git+")
            && let Some(tag_start) = source.find("?tag=")
        {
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

        // Check for registry source (private or crates.io)
        // Source format: "registry+https://..." or "sparse+https://..."
        // For registry deps, use the version requirement as the "tag" equivalent
        if let Some(ref source) = dep.source
            && (source.starts_with("registry+") || source.starts_with("sparse+"))
        {
            // Use version requirement as the pinned version indicator
            // Format: "crate@version" to match git tag format
            let tag = format!("{}@{}", dep.name, dep.req);
            return DependencyState::Pinned { tag };
        }

        // Default to unpinned
        DependencyState::Unpinned
    }

    /// Get commits for a crate since its last tag
    fn get_commits_for_crate(
        &self,
        git: &dyn GitOps,
        crate_name: &str,
        crate_path: Option<&str>,
        last_tag: &Option<String>,
    ) -> Result<Vec<Commit>> {
        use crate::commits::CommitParser;

        let base = last_tag.as_deref().unwrap_or("HEAD~100");
        let commit_data = git.log_commits_with_files(base, 100)?;
        let parser = CommitParser::new();

        let mut commits = Vec::new();
        for (hash, message, files) in commit_data {
            if let Ok(commit) = parser.parse_with_files(&hash, &message, files)
                && commit.affects_crate(crate_name, crate_path)
            {
                commits.push(self.convert_commit(commit));
            }
        }

        Ok(commits)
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
    ///
    /// This loads workspace metadata but does NOT populate commit information.
    /// Use `load_with_context` if you need commit history for release planning.
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Self> {
        WorkspaceLoader::new(workspace_root, fs).load()
    }

    /// Load workspace with full commit information from Context
    ///
    /// This includes commit history since last tag, needed for release planning.
    pub(crate) fn load_with_context(ctx: &Context) -> Result<Self> {
        WorkspaceLoader::with_git(ctx.workspace_root(), &*ctx.fs, &*ctx.git).load()
    }

    /// Load workspace from Context's metadata and git services.
    ///
    /// Uses `ctx.metadata` for crate structure (mockable via `FakeMetadataOps`) and
    /// `ctx.git` for commit history since last tag (mockable via `FakeGitOps`).
    ///
    /// Prefer this over `load_with_context` for all commands. In production both
    /// resolve to the same underlying data sources; in tests both can be faked.
    ///
    /// Note: `external_git_deps` is always empty — `CrateMeta` does not carry that
    /// field yet. Commands that need external git deps must still use `load_with_context`
    /// until `MetadataOps` is extended to supply them.
    pub(crate) fn load_from_metadata(ctx: &Context) -> Result<Self> {
        use super::CrateInfo;

        let loader = WorkspaceLoader::new(ctx.workspace_root(), &*ctx.fs);

        let crate_metas = ctx.metadata.all_crates()?;
        let repo_url = ctx
            .metadata
            .repository_url()?
            .unwrap_or_else(|| "https://github.com/test/repo".to_string());

        let crates: Vec<CrateInfo> = crate_metas
            .into_iter()
            .map(|meta| -> Result<CrateInfo> {
                let internal_deps = meta
                    .internal_deps
                    .into_iter()
                    .map(|dep| {
                        let state = if let Some(source) = dep.source {
                            DependencyState::Pinned { tag: source }
                        } else {
                            DependencyState::Unpinned
                        };
                        (dep.name, state)
                    })
                    .collect();

                let pattern = format!("{}@*", meta.name);
                let last_tag = ctx
                    .git
                    .tags_sorted(&pattern)
                    .ok()
                    .and_then(|tags| tags.into_iter().next());
                let crate_path_str = meta.path.to_str().map(|s| s.to_string());
                let commits_since_tag = loader.get_commits_for_crate(
                    &*ctx.git,
                    &meta.name,
                    crate_path_str.as_deref(),
                    &last_tag,
                )?;

                Ok(CrateInfo {
                    name: meta.name,
                    version: semver::Version::parse(&meta.version)
                        .unwrap_or(semver::Version::new(0, 1, 0)),
                    path: meta.path,
                    internal_deps,
                    external_git_deps: Vec::new(),
                    commits_since_tag,
                    last_tag,
                    is_binary: meta.is_binary,
                    is_proc_macro: meta.is_proc_macro,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(Workspace::from_crates(repo_url, crates))
    }
}

#[cfg(test)]
mod tests {
    /// Test helper to parse git source and extract tag
    fn parse_git_tag(source: &str) -> Option<String> {
        if source.starts_with("git+")
            && let Some(tag_start) = source.find("?tag=")
        {
            let after_tag = &source[tag_start + 5..];
            let tag = if let Some(hash_pos) = after_tag.find('#') {
                &after_tag[..hash_pos]
            } else {
                after_tag
            };
            return Some(tag.to_string());
        }
        None
    }

    /// Test helper to check if a source is a registry source
    fn is_registry_source(source: &str) -> bool {
        source.starts_with("registry+") || source.starts_with("sparse+")
    }

    #[test]
    fn test_parse_git_tag_with_commit() {
        let source = "git+https://github.com/test/repo?tag=crate@0.1.0#abc123def";
        assert_eq!(parse_git_tag(source), Some("crate@0.1.0".to_string()));
    }

    #[test]
    fn test_parse_git_tag_without_commit() {
        let source = "git+https://github.com/test/repo?tag=my-crate@2.0.0";
        assert_eq!(parse_git_tag(source), Some("my-crate@2.0.0".to_string()));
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

    #[test]
    fn test_is_registry_source_crates_io() {
        let source = "registry+https://github.com/rust-lang/crates.io-index";
        assert!(is_registry_source(source));
    }

    #[test]
    fn test_is_registry_source_sparse() {
        let source = "sparse+https://dl.cloudsmith.io/basic/apollo/internal/cargo/";
        assert!(is_registry_source(source));
    }

    #[test]
    fn test_is_registry_source_git_not_registry() {
        let source = "git+https://github.com/test/repo?tag=crate@0.1.0";
        assert!(!is_registry_source(source));
    }
}
