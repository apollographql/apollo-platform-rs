//! Core workspace model types

use super::{DependencyState, ExternalGitDep};
use crate::commits::BumpLevel;
use crate::support::release_settings::Tags;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// A commit affecting a crate
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Commit {
    /// Git commit hash
    pub hash: String,
    /// Full commit message (first line)
    pub message: String,
    /// The type of version bump this commit implies
    pub bump_type: BumpLevel,
    /// Whether this is a breaking change
    pub breaking: bool,
}

#[cfg(test)]
impl Commit {
    /// Create a new commit (test helper)
    pub fn new(hash: impl Into<String>, message: impl Into<String>, bump_type: BumpLevel) -> Self {
        let breaking = matches!(bump_type, BumpLevel::Major);
        Self {
            hash: hash.into(),
            message: message.into(),
            bump_type,
            breaking,
        }
    }
}

/// Information about a crate in the workspace
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct CrateInfo {
    /// Crate name (e.g., "apollo-errors-core")
    pub name: String,
    /// Current version in Cargo.toml
    pub version: Version,
    /// Path to the crate directory relative to workspace root
    pub path: PathBuf,
    /// Internal workspace dependencies and their states
    pub internal_deps: HashMap<String, DependencyState>,
    /// External git dependencies that may need publishing
    pub external_git_deps: Vec<ExternalGitDep>,
    /// Commits affecting this crate since its last release tag
    pub commits_since_tag: Vec<Commit>,
    /// Last release tag for this crate (if any)
    pub last_tag: Option<String>,
    /// Whether this crate produces a binary (vs library-only)
    pub is_binary: bool,
    /// Whether this crate is a proc macro
    pub is_proc_macro: bool,
    /// Whether this crate can be published to a registry (`publish` is not an empty list)
    pub is_publishable: bool,
}

impl CrateInfo {
    /// Returns true if this crate has any commits that trigger a version bump since its last tag.
    /// Commits with `BumpLevel::None` (reconcile, release, merge) don't count as changes.
    pub(crate) fn has_changes(&self) -> bool {
        self.commits_since_tag
            .iter()
            .any(|c| c.bump_type > BumpLevel::None)
    }

    /// Returns true if this crate has never been released (no last_tag)
    pub(crate) fn is_first_release(&self) -> bool {
        self.last_tag.is_none()
    }

    /// Calculate the version bump type based on commits
    pub(crate) fn calculate_bump(&self) -> BumpLevel {
        self.commits_since_tag
            .iter()
            .map(|c| c.bump_type)
            .max()
            .unwrap_or(BumpLevel::None)
    }
}

#[cfg(test)]
impl CrateInfo {
    /// Create a new CrateInfo with default values for optional fields (test helper)
    pub fn new(name: impl Into<String>, version: Version, path: impl Into<PathBuf>) -> Self {
        Self {
            name: name.into(),
            version,
            path: path.into(),
            internal_deps: HashMap::new(),
            external_git_deps: Vec::new(),
            commits_since_tag: Vec::new(),
            last_tag: None,
            is_binary: false,
            is_proc_macro: false,
            is_publishable: true,
        }
    }
}

/// The workspace model - represents the complete state of the workspace
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Workspace {
    /// Repository URL for pinned dependencies
    pub repository: String,
    /// How the crates' release tags are named
    #[serde(skip)]
    pub tags: Tags,
    /// All crates in the workspace, keyed by name
    pub crates: HashMap<String, CrateInfo>,
}

impl Workspace {
    /// Create a workspace from a list of crates, with the default tag names
    pub(crate) fn from_crates(repository: impl Into<String>, crates: Vec<CrateInfo>) -> Self {
        let crates_map = crates.into_iter().map(|c| (c.name.clone(), c)).collect();
        Self {
            repository: repository.into(),
            tags: Tags::default(),
            crates: crates_map,
        }
    }

    /// The version `crate_info` was last released at, read from its last release tag
    pub(crate) fn last_release(&self, crate_info: &CrateInfo) -> Option<Version> {
        let tag = crate_info.last_tag.as_deref()?;
        Version::parse(
            self.tags
                .version(&crate_info.name, tag, self.crates.keys())?,
        )
        .ok()
    }

    /// Get a crate by name
    pub(crate) fn get_crate(&self, name: &str) -> Option<&CrateInfo> {
        self.crates.get(name)
    }

    /// Sort crates in topological order (dependencies before dependents)
    pub(crate) fn topological_sort(
        &self,
        crate_names: &[&str],
    ) -> Result<Vec<String>, TopologicalError> {
        use std::collections::HashSet;

        let crate_set: HashSet<_> = crate_names.iter().cloned().collect();

        // Build in-degree map for the subset (only considering unpinned deps)
        let mut in_degree: HashMap<String, usize> = HashMap::new();
        let mut adj: HashMap<String, Vec<String>> = HashMap::new();

        for &name in crate_names {
            in_degree.insert(name.to_string(), 0);
            adj.insert(name.to_string(), Vec::new());
        }

        for &name in crate_names {
            if let Some(crate_info) = self.crates.get(name) {
                for dep_name in crate_info.internal_deps.keys() {
                    // Consider all deps in the release set for ordering.
                    // Pinned vs unpinned only affects what's included in the release,
                    // not the order - we need correct ordering for cargo publish.
                    if crate_set.contains(dep_name.as_str()) {
                        if let Some(v) = adj.get_mut(dep_name.as_str()) {
                            v.push(name.to_string());
                        }
                        *in_degree.get_mut(name).unwrap() += 1;
                    }
                }
            }
        }

        // Kahn's algorithm
        let mut queue: Vec<String> = in_degree
            .iter()
            .filter(|&(_, &deg)| deg == 0)
            .map(|(name, _)| name.clone())
            .collect();

        // Sort for deterministic output
        queue.sort();

        let mut result = Vec::new();

        while let Some(current) = queue.pop() {
            result.push(current.clone());

            if let Some(neighbors) = adj.get(&current) {
                for neighbor in neighbors {
                    if let Some(deg) = in_degree.get_mut(neighbor) {
                        *deg -= 1;
                        if *deg == 0 {
                            // Insert in sorted position for determinism
                            let pos = queue.binary_search(neighbor).unwrap_or_else(|e| e);
                            queue.insert(pos, neighbor.clone());
                        }
                    }
                }
            }
        }

        if result.len() != crate_names.len() {
            return Err(TopologicalError::CycleDetected);
        }

        Ok(result)
    }
}

/// Error during topological sort
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub(crate) enum TopologicalError {
    #[error("Cycle detected in dependencies")]
    #[diagnostic(help("Check for circular dependencies between crates in the release set"))]
    CycleDetected,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crate_info_has_changes() {
        let mut crate_info = CrateInfo::new("test", Version::new(0, 1, 0), "crates/test");
        assert!(!crate_info.has_changes());

        crate_info
            .commits_since_tag
            .push(Commit::new("abc123", "feat: test", BumpLevel::Minor));
        assert!(crate_info.has_changes());
    }

    #[test]
    fn test_crate_info_has_changes_ignores_none_bump_commits() {
        let mut crate_info = CrateInfo::new("test", Version::new(0, 1, 0), "crates/test");

        // Reconcile commits (BumpLevel::None) don't count as changes
        crate_info.commits_since_tag.push(Commit::new(
            "abc123",
            "chore(reconcile): test v0.1.0 release",
            BumpLevel::None,
        ));
        assert!(!crate_info.has_changes());

        // But adding a real change should make has_changes return true
        crate_info.commits_since_tag.push(Commit::new(
            "def456",
            "fix: actual fix",
            BumpLevel::Patch,
        ));
        assert!(crate_info.has_changes());
    }

    #[test]
    fn test_crate_info_calculate_bump() {
        let mut crate_info = CrateInfo::new("test", Version::new(0, 1, 0), "crates/test");

        // No commits = no bump
        assert_eq!(crate_info.calculate_bump(), BumpLevel::None);

        // Patch commit
        crate_info
            .commits_since_tag
            .push(Commit::new("a", "fix: bug", BumpLevel::Patch));
        assert_eq!(crate_info.calculate_bump(), BumpLevel::Patch);

        // Minor commit takes precedence
        crate_info
            .commits_since_tag
            .push(Commit::new("b", "feat: feature", BumpLevel::Minor));
        assert_eq!(crate_info.calculate_bump(), BumpLevel::Minor);

        // Major commit takes precedence
        crate_info
            .commits_since_tag
            .push(Commit::new("c", "feat!: breaking", BumpLevel::Major));
        assert_eq!(crate_info.calculate_bump(), BumpLevel::Major);
    }

    #[test]
    fn test_workspace_crates_with_unpinned_dep() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                {
                    let mut c = CrateInfo::new("crate-b", Version::new(0, 1, 0), "crates/b");
                    c.internal_deps
                        .insert("crate-a".to_string(), DependencyState::Unpinned);
                    c
                },
                {
                    let mut c = CrateInfo::new("crate-c", Version::new(0, 1, 0), "crates/c");
                    c.internal_deps.insert(
                        "crate-a".to_string(),
                        DependencyState::Pinned {
                            tag: "crate-a@0.1.0".to_string(),
                        },
                    );
                    c
                },
            ],
        );

        // Check that crate-b has unpinned dep to crate-a
        let crate_b = workspace.get_crate("crate-b").unwrap();
        assert!(crate_b.internal_deps.get("crate-a").unwrap().is_unpinned());

        // Check that crate-c has pinned dep to crate-a
        let crate_c = workspace.get_crate("crate-c").unwrap();
        assert!(!crate_c.internal_deps.get("crate-a").unwrap().is_unpinned());
    }

    #[test]
    fn test_workspace_topological_sort() {
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                {
                    let mut c = CrateInfo::new("crate-b", Version::new(0, 1, 0), "crates/b");
                    c.internal_deps
                        .insert("crate-a".to_string(), DependencyState::Unpinned);
                    c
                },
                {
                    let mut c = CrateInfo::new("crate-c", Version::new(0, 1, 0), "crates/c");
                    c.internal_deps
                        .insert("crate-b".to_string(), DependencyState::Unpinned);
                    c
                },
            ],
        );

        let sorted = workspace
            .topological_sort(&["crate-a", "crate-b", "crate-c"])
            .unwrap();
        assert_eq!(sorted, vec!["crate-a", "crate-b", "crate-c"]);
    }

    #[test]
    fn test_workspace_topological_sort_with_pinned_deps() {
        // Pinned deps should also be considered for ordering (needed for cargo publish)
        let workspace = Workspace::from_crates(
            "https://github.com/test/repo",
            vec![
                CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a"),
                {
                    let mut c = CrateInfo::new("crate-b", Version::new(0, 1, 0), "crates/b");
                    c.internal_deps.insert(
                        "crate-a".to_string(),
                        DependencyState::Pinned {
                            tag: "crate-a@0.1.0".to_string(),
                        },
                    );
                    c
                },
            ],
        );

        let sorted = workspace.topological_sort(&["crate-a", "crate-b"]).unwrap();
        // crate-a should come first even though the dep is pinned
        assert_eq!(sorted, vec!["crate-a", "crate-b"]);
    }

    #[test]
    fn test_workspace_validation_unknown_dep() {
        let mut crate_a = CrateInfo::new("crate-a", Version::new(0, 1, 0), "crates/a");
        crate_a
            .internal_deps
            .insert("unknown".to_string(), DependencyState::Unpinned);

        let workspace = Workspace::from_crates("https://github.com/test/repo", vec![crate_a]);

        // Unknown dep should still be present (we just don't validate anymore)
        let crate_a = workspace.get_crate("crate-a").unwrap();
        assert!(crate_a.internal_deps.contains_key("unknown"));
    }
}
