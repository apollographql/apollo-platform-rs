# Dependency Graph

Release Planner builds a dependency graph from workspace metadata to understand relationships between crates.

## Why a Dependency Graph?

When releasing a crate, we need to know:

1. **What does this crate depend on?** - These must be released first
2. **What depends on this crate?** - These may need version bumps

## Graph Construction

The graph is built from `cargo metadata`:

```rust
let metadata = MetadataCommand::new()
    .manifest_path(workspace_root.join("Cargo.toml"))
    .exec()?;
```

For each workspace member, we track:
- **Dependencies**: Other workspace crates it depends on
- **Dependents**: Other workspace crates that depend on it

Only workspace members are tracked - external crates (from crates.io) are ignored.

## Example Graph

Consider this workspace:

```
apollo-cache-rs/
├── apollo-cache          # Core traits and types
├── apollo-cache-memory   # In-memory implementation (depends on apollo-cache)
└── apollo-cache-redis    # Redis implementation (depends on apollo-cache)
```

The dependency graph looks like:

```mermaid
flowchart TD
    AC[apollo-cache]
    ACM[apollo-cache-memory]
    ACR[apollo-cache-redis]

    AC --> ACM
    AC --> ACR
```

## Querying the Graph

### List Dependencies

```bash
just deps apollo-cache-memory
```

Output:
```
Dependencies of apollo-cache-memory:
  - apollo-cache
```

### List Dependents

```bash
just dependents apollo-cache
```

Output:
```
Crates that depend on apollo-cache:
  - apollo-cache-memory
  - apollo-cache-redis
```

### Full Graph

```bash
just dep-graph
```

Output:
```
Workspace Dependency Graph:

apollo-cache v0.1.0
  Used by:
    - apollo-cache-memory
    - apollo-cache-redis

apollo-cache-memory v0.1.0
  Dependencies:
    - apollo-cache

apollo-cache-redis v0.1.0
  Dependencies:
    - apollo-cache

apollo-clients v0.1.0
  (no workspace dependencies)

...
```

## Transitive Dependencies

Release Planner tracks **transitive** dependents - not just direct dependents.

Example:

```mermaid
flowchart TD
    AEC[apollo-errors-core]
    AED[apollo-errors-derive]
    AE[apollo-errors]
    AC[apollo-cache]
    ACM[apollo-cache-memory]

    AEC --> AED --> AE --> AC --> ACM
```

If `apollo-errors-core` has a breaking change:

```bash
just release-plan apollo-errors-core
```

All downstream crates are included:
```
Release Plan:

1. apollo-errors-core 0.1.0 → 0.2.0 (major: breaking changes) ←
2. apollo-errors-derive 0.1.0 → 0.1.1 (patch: dependency update)
3. apollo-errors 0.1.0 → 0.1.1 (patch: dependency update)
4. apollo-cache 0.1.0 → 0.1.1 (patch: dependency update)
5. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)
...
```

## Topological Sorting

Crates must be released in **topological order** - dependencies before dependents.

### Why?

If we release `apollo-cache-memory` before `apollo-cache`:
1. `apollo-cache-memory`'s Cargo.toml references `apollo-cache` 0.1.0
2. But we're about to release `apollo-cache` 0.2.0
3. Version mismatch!

### Algorithm

Release Planner uses Kahn's algorithm for topological sort:

1. Count incoming edges (dependencies) for each crate
2. Start with crates that have no dependencies
3. Process each crate, decrementing dependent counts
4. When a crate reaches zero dependencies, it's ready

### Example

For the release plan above:

| Order | Crate | Why |
|-------|-------|-----|
| 1 | apollo-errors-core | No workspace deps |
| 2 | apollo-errors-derive | Depends only on errors-core (done) |
| 3 | apollo-errors | Depends on derive (done) |
| 4 | apollo-cache | Depends on errors (done) |
| 5 | apollo-cache-memory | Depends on cache (done) |

## Circular Dependencies

Circular dependencies are **not supported** and will cause an error:

```
Error: Circular dependency detected in crates
```

Cargo itself doesn't allow circular dependencies between crates, so this shouldn't occur in practice.

## Graph vs. Workspace Cargo.toml

The graph only includes **workspace members**, not the root workspace Cargo.toml dependencies.

Workspace dependencies in `[workspace.dependencies]` are templates that crates can reference with `{ workspace = true }`. The actual dependency relationships come from each crate's `[dependencies]` section.

## Performance

The graph is built once per command invocation by parsing `cargo metadata`. This is fast for workspaces of this size (~24 crates).

For very large workspaces, the graph could be cached, but this isn't currently implemented.
