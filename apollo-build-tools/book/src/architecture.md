# Architecture

This page describes the internal architecture of Release Planner.

## Module Overview

```
release-planner/src/
├── main.rs          # CLI entry point and command routing
├── commits.rs       # Conventional commit parsing
├── graph.rs         # Dependency graph analysis
├── plan.rs          # Release plan generation and execution
├── version.rs       # Semver version calculations
└── changelog.rs     # Changelog generation
```

## Data Flow

```mermaid
flowchart TD
    CLI[CLI Input<br/>crate name]

    subgraph RP[ReleasePlanner]
        direction TB
        G[graph.rs<br/>Dependency Graph]
        C[commits.rs<br/>Conventional Commits]
        V[version.rs<br/>Semver Calculation]

        G & C & V --> P[plan.rs<br/>Release Plan]
    end

    CLI --> RP

    RP --> OUT[ReleasePlan<br/>items: ReleaseItem<br/>primary_crate: String]
```

## Core Components

### CommitParser (`commits.rs`)

Parses commit messages following the conventional commit specification.

```rust
pub struct ConventionalCommit {
    pub hash: String,
    pub commit_type: String,      // feat, fix, etc.
    pub scope: Option<String>,    // (apollo-cache)
    pub breaking: bool,           // ! indicator
    pub description: String,
    pub body: Option<String>,
    pub pr_number: Option<u32>,
}
```

**Key functionality:**
- Regex-based parsing of conventional commit format
- Detection of breaking change indicator (`!`)
- PR number extraction from description
- `BREAKING CHANGE:` footer detection

### CommitValidator (`commits.rs`)

Validates commits and retrieves commit history from git.

```rust
pub struct CommitValidator {
    workspace_root: PathBuf,
    parser: CommitParser,
}
```

**Key functionality:**
- `validate_commits()` - Check all commits follow format
- `get_commits_since()` - Get commits since a ref
- `get_crate_commits()` - Get commits affecting a specific crate
- `get_last_tag()` - Find the last release tag for a crate

### DependencyGraph (`graph.rs`)

Builds and queries the workspace dependency graph.

```rust
pub struct DependencyGraph {
    metadata: Metadata,           // From cargo_metadata
    workspace_members: HashSet<String>,
    dependencies: HashMap<String, Vec<String>>,
    dependents: HashMap<String, Vec<String>>,
}
```

**Key functionality:**
- `list_crates()` - List all workspace crates
- `get_crate()` - Get info about a specific crate
- `get_dependencies()` - Get crates this crate depends on
- `get_dependents()` - Get crates that depend on this crate
- `get_transitive_dependents()` - Get all downstream dependents
- `topological_sort()` - Sort crates in dependency order

### ReleasePlanner (`plan.rs`)

Orchestrates the release planning and execution.

```rust
pub struct ReleasePlanner {
    workspace_root: PathBuf,
    graph: DependencyGraph,
    commit_validator: CommitValidator,
}
```

**Key functionality:**
- `create_plan()` - Generate a release plan
- `execute_release()` - Update versions, create tags
- `check_breaking_changes()` - Validate with cargo-semver-checks

### ReleasePlan (`plan.rs`)

The output of release planning.

```rust
pub struct ReleasePlan {
    pub items: Vec<ReleaseItem>,
    pub primary_crate: String,
}

pub struct ReleaseItem {
    pub name: String,
    pub current_version: Version,
    pub new_version: Version,
    pub bump_level: BumpLevel,
    pub reason: String,
    pub commits: Vec<ConventionalCommit>,
    pub is_dependency_bump: bool,
}
```

### ChangelogGenerator (`changelog.rs`)

Generates changelogs from commits.

```rust
pub struct ChangelogGenerator {
    commit_validator: CommitValidator,
}
```

**Key functionality:**
- `generate()` - Create changelog entry for a crate
- Groups commits by type (Features, Bug Fixes, Breaking Changes)

## Algorithm: Release Plan Generation

```
create_plan(crate_name, cascade):
    1. Get crate info from dependency graph
    2. Find last release tag for this crate
    3. Get commits since that tag
    4. Determine bump level from commits:
       - Any breaking → Major
       - Any feat → Minor
       - Otherwise → Patch
    5. Create primary ReleaseItem

    If cascade:
        6. Get all transitive dependents
        7. For each dependent:
           a. Get its commits since last tag
           b. Determine its bump level
           c. Ensure at least Patch (for dependency update)
           d. Create ReleaseItem

    8. Topologically sort all items
    9. Return ReleasePlan
```

## Algorithm: Topological Sort

Crates must be released in dependency order (dependencies before dependents).

```
topological_sort(crates):
    1. Build in-degree map (count of dependencies for each crate)
    2. Initialize queue with crates having in-degree 0
    3. While queue not empty:
       a. Pop crate from queue
       b. Add to result
       c. Decrement in-degree of its dependents
       d. Add dependents with in-degree 0 to queue
    4. Return sorted list
```

## External Dependencies

| Crate | Purpose |
|-------|---------|
| `clap` | CLI argument parsing |
| `cargo_metadata` | Parse workspace Cargo.toml |
| `gix` | Git operations (currently using Command) |
| `semver` | Semantic version parsing and comparison |
| `toml_edit` | Edit Cargo.toml files preserving formatting |
| `regex` | Conventional commit parsing |
| `chrono` | Date formatting for changelogs |
| `colored` | Terminal output formatting |
| `miette` | Error handling and display |

## Integration Points

### Git

Release Planner uses git commands for:
- Getting commit history (`git log`)
- Finding tags (`git tag -l`)
- Creating commits (`git commit`)
- Creating tags (`git tag`)
- Staging files (`git add`)

### cargo-semver-checks

Used for breaking change detection:
```bash
cargo semver-checks --package <crate> --baseline-rev <tag>
```

The `--baseline-rev` flag is critical - it compares against a git tag rather than crates.io, since these crates aren't published.

### cargo_metadata

Used to read workspace structure:
- List of workspace members
- Dependencies between crates
- Crate versions and paths
