# Architecture

This page describes the internal architecture of apollo-build-tools.

## Module Overview

```
apollo-build-tools/src/
├── main.rs                 # CLI entry point
├── cmd/                    # Command implementations
│   ├── release/           # Release commands (plan, start, rc, abort)
│   ├── changeset/         # Changeset commands (new, list, preview, rollup)
│   ├── check/             # Validation commands (commits, pr, release)
│   ├── info/              # Info commands (crates, deps, changelog, select)
│   └── pr/                # PR creation
├── core/                   # Shared utilities
│   ├── services/          # Service traits for I/O abstraction
│   │   ├── mod.rs         # FileOps, CargoOps, GitOps, GithubOps traits
│   │   ├── context.rs     # Context for dependency injection
│   │   ├── real/          # Production implementations
│   │   └── fake/          # Test doubles (FakeFileOps)
│   ├── config.rs          # Release configuration
│   ├── conventional.rs    # Conventional commit parsing
│   ├── commit_types.rs    # Change type classification
│   └── interactive.rs     # Interactive prompts
├── workspace/              # Workspace model
│   ├── model.rs           # CrateInfo, Workspace types
│   ├── loader.rs          # Workspace loading from Cargo.toml
│   └── dependency.rs      # Dependency state (pinned/unpinned)
├── release_plan/           # Release planning
│   ├── plan.rs            # Release plan generation
│   └── types.rs           # ReleasePlan, CrateRelease types
├── changelog_rollup/       # Changelog collection and generation
│   ├── rollup.rs          # Rollup and smart merge logic
│   └── collector.rs       # Changeset file collection
├── commits.rs              # Commit history parsing
└── version.rs              # Version manipulation
```

## Data Flow

```mermaid
flowchart TD
    CLI[CLI Command]
    CTX[Context<br/>Dependency Injection]

    subgraph WS[Workspace]
        L[loader.rs<br/>Load Cargo.toml]
        M[model.rs<br/>CrateInfo, deps]
        D[dependency.rs<br/>Pinned/Unpinned]
    end

    subgraph RP[Release Planning]
        P[plan.rs<br/>create_release_plan]
        T[types.rs<br/>ReleasePlan]
    end

    subgraph Services[Service Traits]
        FO[FileOps<br/>File system]
        GO[GitOps<br/>Git operations]
        GHO[GithubOps<br/>GitHub API]
        CO[CargoOps<br/>Cargo commands]
    end

    CLI --> CTX
    CTX --> WS
    WS --> RP
    RP --> Services
    Services --> OUT[Git branches, PRs, tags]
```

## Core Components

### Service Abstraction (`core/services/`)

All I/O operations are abstracted behind trait interfaces, enabling testability through dependency injection.

**`FileOps`** - File system operations:
```rust
pub trait FileOps {
    fn read(&self, path: &Path) -> Result<String>;
    fn write(&self, path: &Path, content: &str) -> Result<()>;
    fn append(&self, path: &Path, content: &str) -> Result<()>;
    fn exists(&self, path: &Path) -> bool;
    fn read_dir(&self, path: &Path) -> Result<Vec<PathBuf>>;
    fn remove_file(&self, path: &Path) -> Result<()>;
}
```

**`Context`** - Dependency injection container:
```rust
pub struct Context {
    pub fs: Box<dyn FileOps>,
    pub git: Box<dyn GitOps>,
    pub github: Box<dyn GithubOps>,
    pub cargo: Box<dyn CargoOps>,
    // ... configuration
}
```

**Test doubles** - The `fake/` module provides in-memory implementations:
```rust
// FakeFileOps - in-memory filesystem for testing
let fs = FakeFileOps::with_files([
    ("/workspace/Cargo.toml", "[package]\nname = \"test\""),
]);

// Use in tests without touching real filesystem
update_cargo_toml_version(&path, &version, &fs)?;
assert!(fs.get(&path).unwrap().contains("version = \"2.0.0\""));
```

### Workspace (`workspace/`)

The workspace module understands the Cargo workspace structure and dependency relationships.

**`model.rs`** - Core types:
```rust
pub struct Workspace {
    pub root: PathBuf,
    pub crates: HashMap<String, CrateInfo>,
}

pub struct CrateInfo {
    pub name: String,
    pub version: Version,
    pub path: PathBuf,
    pub dependencies: Vec<DependencyInfo>,
}
```

**`dependency.rs`** - Dependency state:
```rust
pub enum DependencyState {
    /// Pinned to a git tag (stable reference)
    Pinned { tag: String },
    /// Path dependency (needs to release together)
    Unpinned,
}
```

**Key insight**: Unpinned (path) dependencies signal that crates must release together.

### Release Planning (`release_plan/`)

The release plan module determines what needs to be released and in what order.

**`plan.rs`** - Plan generation:
```rust
pub fn create_release_plan(
    workspace: &Workspace,
    primary_crate: &str,
) -> Result<ReleasePlan>
```

**`types.rs`** - Plan structure:
```rust
pub struct ReleasePlan {
    pub primary_crate: String,
    pub primary_version: Version,
    pub releases: Vec<CrateRelease>,
    pub repin_only: Vec<RepinAction>,
}

pub struct CrateRelease {
    pub name: String,
    pub current_version: Version,
    pub new_version: Version,
    pub reason: ReleaseReason,
}
```

### Release Commands (`cmd/release/`)

Implements the CI-driven release branch workflow:

- **`StartCmd`** - Creates release branch (CI creates prep branch and PR)
- **`RcCmd`** - Creates and tags RC releases
- **`AbortCmd`** - Deletes all branches for an in-progress release
- **`PlanCmd`** - Shows release plan without creating branches
- **`ShipCmd`** - Triggers the ship workflow once the prep PR has merged
- **`CiCommands`** - The `release ci` steps the workflows run, such as `PrepCmd` (updates the prep branch) and `MergeBackCmd` (opens the merge-back PR)

### Changelog (`changelog_rollup/`)

Handles file-based changeset entries in `crate/changesets/` directories.

**`collector.rs`** - Collects changeset files:
```rust
pub struct ChangelogCollector { /* ... */ }

impl ChangelogCollector {
    /// Collect all changelog entries from a crate's changesets directory
    pub fn collect(&self, crate_path: &Path, fs: &dyn FileOps) -> Result<Vec<ChangelogEntry>>;
}
```

**`rollup.rs`** - Generates and merges changelogs:
```rust
pub struct ChangelogRollup { /* ... */ }

impl ChangelogRollup {
    /// Roll up entries into CHANGELOG.md
    pub fn rollup(&self, crate_path: &Path, version: &str, dry_run: bool, fs: &dyn FileOps) -> Result<String>;

    /// Smart merge for prep branch (preserves manual edits)
    pub fn smart_merge(&self, crate_path: &Path, version: &str, fs: &dyn FileOps) -> Result<()>;
}
```

### Git Operations (`GitOps` trait)

Abstracted through the `GitOps` trait with `RealGitOps` implementation:
- Branch operations (create, checkout, delete, merge)
- Commit operations (add, commit)
- Tag operations (create, push)
- Query operations (branch exists, current branch, list branches)

### GitHub Operations (`GithubOps` trait)

Abstracted through the `GithubOps` trait, using `gh` CLI:
- PR creation and querying
- Release management

## Algorithm: Release Plan Generation

```
create_release_plan(workspace, primary_crate):
    1. Get commits since last release tag
    2. Determine version bump from conventional commits:
       - breaking! → Major
       - feat → Minor
       - fix/other → Patch
    3. Find crates with unpinned dependencies to primary:
       - These must release together
    4. For each releasing crate:
       - Calculate its version bump
       - At minimum: Patch (for dependency update)
    5. Topologically sort by dependency order
    6. Return ReleasePlan
```

## Algorithm: Smart Changelog Merge

Used when updating the prep branch to preserve manual edits:

```
smart_merge(existing_changelog, new_entries, version):
    1. Find the `## [version]` section and its `###` categories,
       skipping headings inside code fences
       - No section: fall back to a regular rollup
    2. Collect new entries from changesets/ directory
    3. Skip an entry whose exact text already starts a line in the section
    4. For each change type, in section order:
       - Category exists: insert the entries after its last line
       - Category missing: insert a new category before the first known
         category that sorts after it, else after the last known category,
         else at the end of the section
    5. Write CHANGELOG.md; every byte outside the insertions is unchanged
```

## External Dependencies

| Crate | Purpose |
|-------|---------|
| `clap` | CLI argument parsing |
| `cargo_metadata` | Parse workspace Cargo.toml |
| `semver` | Semantic version parsing |
| `toml_edit` | Edit Cargo.toml preserving formatting |
| `regex` | Conventional commit parsing |
| `chrono` | Date formatting |
| `colored` | Terminal output |
| `miette` | Error handling |
| `cliclack` | Interactive prompts |

## Integration Points

### Git

All git operations go through `core/git.rs`:
- Commit history (`git log`)
- Tags (`git tag`)
- Branches (`git branch`, `git checkout`)
- Pushing (`git push`)

### GitHub

PR and release operations use the `gh` CLI through `core/github.rs`.

### cargo-semver-checks

Used for breaking change detection in CI:
```bash
cargo semver-checks --package <crate> --baseline-rev <tag>
```
