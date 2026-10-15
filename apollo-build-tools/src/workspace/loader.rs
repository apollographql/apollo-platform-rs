//! Workspace loader - loads workspace state from disk

use super::{Commit, CrateInfo, DependencyState, ExternalGitDep, Workspace};
use crate::cmd::release::manifest::ReleaseManifest;
use crate::commits::ConventionalCommit;
use crate::services::{Context, FileOps, GitOps};
use crate::support::release_settings::{ReleaseSettings, Tags};
use cargo_metadata::{Dependency, Metadata, MetadataCommand};
use miette::{IntoDiagnostic, Result};
use semver::Version;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Loads workspace state from disk
struct WorkspaceLoader<'a> {
    workspace_root: std::path::PathBuf,
    fs: &'a dyn FileOps,
}

impl<'a> WorkspaceLoader<'a> {
    fn new(workspace_root: &Path, fs: &'a dyn FileOps) -> Self {
        Self {
            workspace_root: workspace_root.to_path_buf(),
            fs,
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
        let publishable_members = self.get_publishable_members(&metadata);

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
            let internal_deps = self.parse_internal_dependencies(
                &package.dependencies,
                &workspace_members,
                &publishable_members,
            );

            // Parse external git dependencies that may need publishing
            let external_git_deps =
                self.parse_external_git_dependencies(&package.dependencies, &workspace_members);

            let last_tag = None;
            let commits_since_tag = Vec::new();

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

            // publish = false is represented as Some([]) in cargo_metadata
            let is_publishable = package.publish.as_deref() != Some(&[]);

            crates.push(CrateInfo {
                name: package.name.to_string(),
                version,
                path: crate_path,
                internal_deps,
                external_git_deps,
                commits_since_tag,
                last_tag,
                is_binary,
                is_proc_macro,
                is_publishable,
            });
        }

        Ok(Workspace {
            tags: ReleaseSettings::load(&self.workspace_root, self.fs)?.tags,
            ..Workspace::from_crates(repository, crates)
        })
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
            .map(|p| p.name.to_string())
            .collect()
    }

    /// Get set of publishable workspace member names (excludes `publish = false` crates)
    fn get_publishable_members(&self, metadata: &Metadata) -> HashSet<String> {
        metadata
            .workspace_members
            .iter()
            .filter_map(|id| metadata.packages.iter().find(|p| &p.id == id))
            .filter(|p| p.publish.as_deref() != Some(&[]))
            .map(|p| p.name.to_string())
            .collect()
    }

    /// Parse internal dependencies from cargo_metadata
    fn parse_internal_dependencies(
        &self,
        dependencies: &[Dependency],
        workspace_members: &HashSet<String>,
        publishable_members: &HashSet<String>,
    ) -> HashMap<String, DependencyState> {
        let mut deps = HashMap::new();

        for dep in dependencies {
            // Only track workspace members
            if !workspace_members.contains(&dep.name) {
                continue;
            }

            // Skip dev-dependencies unless the dep is publishable. Publishable
            // dev-deps must exist on the registry before cargo will accept the
            // publishing crate, so they must be released in the same batch.
            if dep.kind == cargo_metadata::DependencyKind::Development
                && !publishable_members.contains(&dep.name)
            {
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
            if let Some(source) = source_repr(dep)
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
        if let Some(source) = source_repr(dep)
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
        if let Some(source) = source_repr(dep)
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

    /// Get commits for a crate since its last tag.
    ///
    /// Skips commits the last release picked onto its release branch: they
    /// already shipped, even though the tag is not an ancestor of them.
    fn get_commits_for_crate(
        &self,
        git: &dyn GitOps,
        crate_name: &str,
        crate_path: Option<&str>,
        last_tag: &Option<String>,
    ) -> Result<Vec<Commit>> {
        use crate::commits::CommitParser;

        let base = last_tag.as_deref().unwrap_or("HEAD~100");
        let picked = match last_tag {
            Some(tag) => ReleaseManifest::picked_at(git, tag)?,
            None => HashSet::new(),
        };
        let commit_data = git.log_commits_with_files(base, 100)?;
        let parser = CommitParser::new();

        let mut commits = Vec::new();
        for (hash, message, files) in commit_data {
            if picked.contains(&hash) {
                continue;
            }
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

/// The dependency's source as Cargo reports it, e.g. `git+https://...` or `registry+https://...`
fn source_repr(dep: &Dependency) -> Option<&str> {
    dep.source.as_ref().map(|source| source.repr.as_str())
}

/// Whether `tag` marks a final release of `krate`.
///
/// A prerelease such as `crate@1.0.0-rc.1` is not a release, whatever its identifier: a
/// crate's last release, and the version its dependents re-pin to, must skip it. Version
/// sorting alone doesn't, because git ranks `crate@1.0.0-rc.1` above `crate@1.0.0`.
fn is_final_release_tag(
    tags: &Tags,
    krate: &str,
    tag: &str,
    crates: impl IntoIterator<Item = impl AsRef<str>>,
) -> bool {
    tags.version(krate, tag, crates)
        .and_then(|version| Version::parse(version).ok())
        .is_some_and(|version| version.pre.is_empty())
}

/// Extension trait for loading workspace
impl Workspace {
    /// Load workspace from the given root directory.
    ///
    /// Does not populate commit history. Use [`Workspace::load_from_metadata`] when
    /// commit history is needed.
    pub(crate) fn load(workspace_root: &Path, fs: &dyn FileOps) -> Result<Self> {
        WorkspaceLoader::new(workspace_root, fs).load()
    }

    /// Load workspace from Context's metadata and git services.
    ///
    /// Uses `ctx.metadata` for crate structure (mockable via `FakeMetadataOps`) and
    /// `ctx.git` for commit history since last tag (mockable via `FakeGitOps`).
    ///
    /// Note: `external_git_deps` is always empty — `CrateMeta` does not carry that
    /// field yet.
    pub(crate) fn load_from_metadata(ctx: &Context) -> Result<Self> {
        use super::CrateInfo;

        let loader = WorkspaceLoader::new(ctx.workspace_root(), &*ctx.fs);

        let crate_metas = ctx.metadata.all_crates()?;
        let repo_url = ctx
            .metadata
            .repository_url()?
            .unwrap_or_else(|| "https://github.com/test/repo".to_string());
        let tags = ReleaseSettings::load(ctx.workspace_root(), &*ctx.fs)?.tags;
        let crate_names: Vec<String> = crate_metas.iter().map(|meta| meta.name.clone()).collect();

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

                let last_tag = ctx
                    .git
                    .tags_sorted(&tags.glob(&meta.name))
                    .ok()
                    .and_then(|found| {
                        found
                            .into_iter()
                            .find(|tag| is_final_release_tag(&tags, &meta.name, tag, &crate_names))
                    });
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
                    is_publishable: meta.is_publishable,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        Ok(Workspace {
            tags,
            ..Workspace::from_crates(repo_url, crates)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::release_plan::create_release_plan;
    use crate::services::fake::{
        FakeCargoOps, FakeFileOps, FakeGitOps, FakeGithubOps, FakeMetadataOps, FakeSemverOps,
    };
    use crate::services::{CrateMeta, RealFileOps};

    /// Runs `cargo metadata` on `tests/fixtures/workspace`, which covers each dependency source
    fn load_fixture() -> Workspace {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workspace");
        Workspace::load(&root, &RealFileOps).expect("fixture workspace loads")
    }

    /// Loads a workspace where `app` has an unpinned path dependency on `core`, which has `core_tags`
    fn load_with_core_tags(core_tags: &[&str]) -> Workspace {
        let metadata = FakeMetadataOps::new()
            .with_crate(CrateMeta::library("core", "core"))
            .with_crate(CrateMeta::library("app", "app").with_dep("core"));
        let git = FakeGitOps::new().with_tags(core_tags.iter().copied().chain(["app@0.1.0"]));
        let ctx = Context::test_with_all_fakes(
            git,
            FakeCargoOps::new(),
            FakeGithubOps::new(),
            FakeFileOps::new(),
            metadata,
            FakeSemverOps::new(),
        );
        Workspace::load_from_metadata(&ctx).expect("workspace loads")
    }

    /// The `(dependency, version)` pins a release of `app` would apply
    fn app_release_pins(workspace: &Workspace) -> Vec<(String, String)> {
        create_release_plan(workspace, "app")
            .expect("release plan")
            .dependency_pins
            .into_iter()
            .map(|pin| (pin.dependency, pin.version.to_string()))
            .collect()
    }

    fn last_tag<'a>(workspace: &'a Workspace, name: &str) -> Option<&'a str> {
        workspace.get_crate(name)?.last_tag.as_deref()
    }

    #[test]
    fn test_rc_in_flight_is_not_last_release() {
        let workspace = load_with_core_tags(&["core@0.1.0", "core@0.2.0-rc.1", "core@0.2.0-rc.2"]);

        assert_eq!(last_tag(&workspace, "core"), Some("core@0.1.0"));
        assert_eq!(
            app_release_pins(&workspace),
            [("core".to_string(), "0.1.0".to_string())]
        );
    }

    #[test]
    fn test_final_after_rc_is_last_release() {
        let workspace = load_with_core_tags(&["core@0.1.0", "core@0.2.0-rc.1", "core@0.2.0"]);

        assert_eq!(last_tag(&workspace, "core"), Some("core@0.2.0"));
        assert_eq!(
            app_release_pins(&workspace),
            [("core".to_string(), "0.2.0".to_string())]
        );
    }

    #[test]
    fn test_crate_with_only_rc_tags_has_no_last_release() {
        let workspace = load_with_core_tags(&["core@0.1.0-rc.1"]);

        assert_eq!(last_tag(&workspace, "core"), None);
        assert!(app_release_pins(&workspace).is_empty());
    }

    fn pinned(tag: &str) -> DependencyState {
        DependencyState::Pinned {
            tag: tag.to_string(),
        }
    }

    #[test]
    fn test_load_fixture_crates() {
        let workspace = load_fixture();

        assert_eq!(workspace.repository, "https://github.com/example/fixture");
        let mut names: Vec<_> = workspace.crates.keys().map(String::as_str).collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "fixture-app",
                "fixture-core",
                "fixture-macros",
                "fixture-plugin"
            ]
        );

        let app = workspace.get_crate("fixture-app").unwrap();
        assert_eq!(app.path, Path::new("app"));
        assert!(app.is_binary);
        assert!(!app.is_publishable);
        assert!(workspace.get_crate("fixture-macros").unwrap().is_proc_macro);
    }

    #[test]
    fn test_load_fixture_dependency_states() {
        let workspace = load_fixture();
        let deps = |name: &str| &workspace.get_crate(name).unwrap().internal_deps;

        let app = deps("fixture-app");
        assert_eq!(app["fixture-core"], DependencyState::Unpinned);
        assert_eq!(app["fixture-macros"], pinned("fixture-macros@^0.2.0"));
        assert_eq!(
            deps("fixture-macros")["fixture-core"],
            pinned("fixture-core@^0.1.0")
        );
        assert_eq!(
            deps("fixture-plugin")["fixture-core"],
            pinned("fixture-core@0.1.0")
        );
    }

    #[test]
    fn test_load_fixture_external_git_deps() {
        let workspace = load_fixture();
        let plugin = workspace.get_crate("fixture-plugin").unwrap();

        // The git dev-dependency is skipped; the git-tagged workspace member is internal
        assert_eq!(
            plugin.external_git_deps,
            [ExternalGitDep {
                name: "external-dep".to_string(),
                git_url: "https://github.com/example/external".to_string(),
                commit: "abc123".to_string(),
                base_version: Version::new(0, 0, 7),
                crates: vec!["external-dep".to_string()],
            }]
        );
    }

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
