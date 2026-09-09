//! Test fixtures for workspace model
//!
//! These fixtures provide pre-built workspace configurations for testing
//! release planning logic without needing a real git repository.

use super::{Commit, CrateInfo, DependencyState, Workspace};
use crate::commits::BumpLevel;
use semver::Version;
use std::collections::HashMap;

/// Helper to create a commit with standard fields
pub fn commit(msg: &str, bump: BumpLevel) -> Commit {
    Commit::new("abc123def456", msg, bump)
}

/// Helper to create a feature commit (minor bump)
pub fn feat(msg: &str) -> Commit {
    commit(&format!("feat: {msg}"), BumpLevel::Minor)
}

/// Helper to create a fix commit (patch bump)
pub fn fix(msg: &str) -> Commit {
    commit(&format!("fix: {msg}"), BumpLevel::Patch)
}

/// Helper to create a breaking change commit (major bump)
pub fn breaking(msg: &str) -> Commit {
    commit(&format!("feat!: {msg}"), BumpLevel::Major)
}

/// Builder for creating CrateInfo in tests
pub struct CrateBuilder {
    name: String,
    version: Version,
    path: String,
    internal_deps: HashMap<String, DependencyState>,
    commits: Vec<Commit>,
    last_tag: Option<String>,
    is_binary: bool,
    is_proc_macro: bool,
    is_publishable: bool,
}

impl CrateBuilder {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            version: Version::new(0, 1, 0),
            path: format!("crates/{name}"),
            internal_deps: HashMap::new(),
            commits: Vec::new(),
            last_tag: Some(format!("{name}@0.1.0")),
            is_binary: false,
            is_proc_macro: false,
            is_publishable: true,
        }
    }

    pub fn binary(mut self) -> Self {
        self.is_binary = true;
        self
    }

    pub fn proc_macro(mut self) -> Self {
        self.is_proc_macro = true;
        self
    }

    pub fn not_publishable(mut self) -> Self {
        self.is_publishable = false;
        self
    }

    pub fn pinned_dep(mut self, name: &str, tag: &str) -> Self {
        self.internal_deps.insert(
            name.to_string(),
            DependencyState::Pinned {
                tag: tag.to_string(),
            },
        );
        self
    }

    pub fn unpinned_dep(mut self, name: &str) -> Self {
        self.internal_deps
            .insert(name.to_string(), DependencyState::Unpinned);
        self
    }

    pub fn commit(mut self, commit: Commit) -> Self {
        self.commits.push(commit);
        self
    }

    pub fn no_last_tag(mut self) -> Self {
        self.last_tag = None;
        self
    }

    pub fn version(mut self, version: &str) -> Self {
        self.version = Version::parse(version).expect("Invalid version");
        // Update last_tag to match the new version
        self.last_tag = Some(format!("{}@{}", self.name, self.version));
        self
    }

    pub fn build(self) -> CrateInfo {
        CrateInfo {
            name: self.name,
            version: self.version,
            path: self.path.into(),
            internal_deps: self.internal_deps,
            external_git_deps: Vec::new(),
            commits_since_tag: self.commits,
            last_tag: self.last_tag,
            is_binary: self.is_binary,
            is_proc_macro: self.is_proc_macro,
            is_publishable: self.is_publishable,
        }
    }
}

/// Simple workspace: one crate with changes, no deps
pub fn single_crate_with_changes() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("my-crate")
                .commit(feat("add new feature"))
                .build(),
        ],
    )
}

/// Simple workspace: one crate with no changes
pub fn single_crate_no_changes() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![CrateBuilder::new("my-crate").build()],
    )
}

/// Simple workspace: one crate, first release (no previous tag)
pub fn single_crate_first_release() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("my-crate")
                .no_last_tag()
                .commit(feat("initial feature"))
                .build(),
        ],
    )
}

/// Two crates: B depends on A (pinned)
///
/// When A is released, B is not included (it uses pinned dep)
pub fn two_crates_pinned() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(fix("bug fix")).build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                .build(),
        ],
    )
}

/// Two crates: B depends on A (unpinned)
///
/// When A is released, B must also release (it uses unpinned/path dep)
pub fn two_crates_unpinned() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(feat("new API")).build(),
            CrateBuilder::new("crate-b")
                .unpinned_dep("crate-a")
                .commit(feat("use new API"))
                .build(),
        ],
    )
}

/// Two crates: B depends on A (unpinned), but B has no changes
///
/// When A is released, B is re-pinned but not released
pub fn two_crates_unpinned_no_b_changes() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(fix("bug fix")).build(),
            CrateBuilder::new("crate-b")
                .unpinned_dep("crate-a")
                // No commits for crate-b
                .build(),
        ],
    )
}

/// Three crates: C -> B -> A (transitive unpinned)
///
/// When A is released, both B and C must also release
pub fn three_crates_transitive() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                .commit(feat("new trait"))
                .build(),
            CrateBuilder::new("crate-b")
                .unpinned_dep("crate-a")
                .commit(feat("implement trait"))
                .build(),
            CrateBuilder::new("crate-c")
                .unpinned_dep("crate-b")
                .commit(feat("use implementation"))
                .build(),
        ],
    )
}

/// Diamond dependency: D -> B, D -> C, B -> A, C -> A (all unpinned)
///
/// ```text
///     A
///    / \
///   B   C
///    \ /
///     D
/// ```
pub fn diamond_dependency() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                .commit(feat("base feature"))
                .build(),
            CrateBuilder::new("crate-b")
                .unpinned_dep("crate-a")
                .commit(feat("b feature"))
                .build(),
            CrateBuilder::new("crate-c")
                .unpinned_dep("crate-a")
                .commit(feat("c feature"))
                .build(),
            CrateBuilder::new("crate-d")
                .unpinned_dep("crate-b")
                .unpinned_dep("crate-c")
                .commit(feat("d feature"))
                .build(),
        ],
    )
}

/// Workspace with breaking change
pub fn breaking_change() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("my-crate")
                .commit(breaking("remove deprecated API"))
                .build(),
        ],
    )
}

/// Circular unpinned dependency (invalid - should fail validation)
///
/// A -> B -> A (all unpinned)
pub fn circular_dependency() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                .unpinned_dep("crate-b")
                .commit(feat("a feature"))
                .build(),
            CrateBuilder::new("crate-b")
                .unpinned_dep("crate-a")
                .commit(feat("b feature"))
                .build(),
        ],
    )
}

/// Mixed dependency states - some pinned, some unpinned
pub fn mixed_dependencies() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("core").commit(fix("core fix")).build(),
            CrateBuilder::new("utils")
                .commit(feat("utils feature"))
                .build(),
            // app depends on both: core is unpinned (needs changes), utils is pinned
            CrateBuilder::new("app")
                .unpinned_dep("core")
                .pinned_dep("utils", "utils@0.1.0")
                .commit(feat("use new core API"))
                .build(),
        ],
    )
}

/// Binary crate with unpinned dependency (invalid - should fail validation)
///
/// Binaries must pin all internal dependencies
pub fn binary_with_unpinned_dep() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("lib-a")
                .commit(feat("lib feature"))
                .build(),
            CrateBuilder::new("my-bin")
                .binary()
                .unpinned_dep("lib-a")
                .commit(feat("use lib"))
                .build(),
        ],
    )
}

/// Pre-1.0 minor cascade: B (pinned) depends on A (feat -> minor)
///
/// When A gets a pre-1.0 minor bump, B must also release so users can
/// get the new A version (semver: "0.1" won't accept "0.2")
pub fn pre1_minor_cascade_pinned() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                .commit(feat("new feature"))
                .build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                // No changes - will get patch bump due to cascade
                .build(),
        ],
    )
}

/// Pre-1.0 minor cascade: patch bump does NOT cascade
///
/// A has fix (patch), B depends on A. Patch bumps don't cascade.
pub fn pre1_patch_no_cascade() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(fix("bug fix")).build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                .build(),
        ],
    )
}

/// Pre-1.0 minor cascade: transitive C -> B -> A
///
/// A gets minor bump -> B is added -> B has changes (minor) -> C is added
pub fn pre1_minor_cascade_transitive() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(feat("new API")).build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                .commit(feat("use new API")) // Has changes -> minor bump -> cascades
                .build(),
            CrateBuilder::new("crate-c")
                .pinned_dep("crate-b", "crate-b@0.1.0")
                // No changes - will get patch bump
                .build(),
        ],
    )
}

/// Pre-1.0 minor cascade stops at patch: C -> B -> A
///
/// A gets minor bump -> B is added -> B has NO changes (patch) -> cascade stops
pub fn pre1_minor_cascade_stops_at_patch() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a").commit(feat("new API")).build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                // No changes - gets patch bump, doesn't cascade
                .build(),
            CrateBuilder::new("crate-c")
                .pinned_dep("crate-b", "crate-b@0.1.0")
                .build(),
        ],
    )
}

/// Post-1.0 minor does NOT cascade (semver allows "1.x" to accept "1.y")
pub fn post1_minor_no_cascade() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                .version("1.0.0")
                .commit(feat("new feature"))
                .build(),
            CrateBuilder::new("crate-b")
                .version("1.0.0")
                .pinned_dep("crate-a", "crate-a@1.0.0")
                .build(),
        ],
    )
}

/// Pre-1.0 force release: primary has no changes but should still cascade
///
/// When using --force on a crate with no changes, the user can select
/// a minor bump. Dependents must be included in the release set.
pub fn pre1_force_release_cascade() -> Workspace {
    Workspace::from_crates(
        "https://github.com/test/repo",
        vec![
            CrateBuilder::new("crate-a")
                // No commits - simulates --force release
                .build(),
            CrateBuilder::new("crate-b")
                .pinned_dep("crate-a", "crate-a@0.1.0")
                .build(),
            CrateBuilder::new("crate-c")
                .pinned_dep("crate-b", "crate-b@0.1.0")
                .build(),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_crate_fixture() {
        let ws = single_crate_with_changes();
        assert_eq!(ws.crates.len(), 1);
        let my_crate = ws.get_crate("my-crate").unwrap();
        assert!(my_crate.has_changes());
    }

    #[test]
    fn test_two_crates_pinned_fixture() {
        let ws = two_crates_pinned();
        assert_eq!(ws.crates.len(), 2);

        let a = ws.get_crate("crate-a").unwrap();
        let b = ws.get_crate("crate-b").unwrap();
        assert!(a.has_changes());
        assert!(!b.has_changes());

        // B's dep to A is pinned
        assert!(b.internal_deps["crate-a"].is_pinned());
    }

    #[test]
    fn test_two_crates_unpinned_fixture() {
        let ws = two_crates_unpinned();
        assert_eq!(ws.crates.len(), 2);

        // B's dep to A is unpinned
        let b = ws.get_crate("crate-b").unwrap();
        assert!(b.internal_deps["crate-a"].is_unpinned());
    }

    #[test]
    fn test_diamond_fixture() {
        let ws = diamond_dependency();
        assert_eq!(ws.crates.len(), 4);

        // D depends on both B and C
        let d = ws.get_crate("crate-d").unwrap();
        assert!(d.internal_deps.contains_key("crate-b"));
        assert!(d.internal_deps.contains_key("crate-c"));
    }

    #[test]
    fn test_circular_validation() {
        // Circular dependencies can still be created but we just don't validate them
        // The topological sort will fail if there's a cycle in the release set
        let ws = circular_dependency();
        assert_eq!(ws.crates.len(), 2);

        // Verify both crates have the circular deps
        let a = ws.get_crate("crate-a").unwrap();
        let b = ws.get_crate("crate-b").unwrap();
        assert!(a.internal_deps.contains_key("crate-b"));
        assert!(b.internal_deps.contains_key("crate-a"));
    }
}
