# Version Calculation

Release Planner automatically calculates version bumps based on conventional commits and semantic versioning rules.

## Semantic Versioning

Versions follow the format `MAJOR.MINOR.PATCH`:

| Component | When to Increment |
|-----------|-------------------|
| **MAJOR** | Breaking changes to public API |
| **MINOR** | New features (backwards compatible) |
| **PATCH** | Bug fixes (backwards compatible) |

## Commit to Version Mapping

### Bump Levels

| Commit Type | Bump Level | Example |
|-------------|------------|---------|
| `feat!:` | Major | `feat!: remove deprecated API` |
| `fix!:` | Major | `fix!: change error type` |
| `any!:` | Major | `refactor!: rename public struct` |
| `feat:` | Minor | `feat: add caching support` |
| `fix:` | Patch | `fix: handle edge case` |
| `perf:` | Patch | `perf: optimize hot path` |

### Priority Rules

When multiple commits affect a crate, the **highest** bump level wins:

```
Commits:
  - fix: correct typo in docs       → Patch
  - feat: add new method            → Minor
  - fix: handle null input          → Patch

Result: Minor (0.1.0 → 0.2.0)
```

With breaking changes:

```
Commits:
  - feat: add new feature           → Minor
  - feat!: change return type       → Major

Result: Major (0.1.0 → 1.0.0)
```

## Calculation Algorithm

```rust
fn calculate_bump(commits: &[ConventionalCommit]) -> BumpLevel {
    commits
        .iter()
        .map(|c| c.bump_level())
        .max()
        .unwrap_or(BumpLevel::None)
}
```

For each commit:
```rust
fn bump_level(&self) -> BumpLevel {
    if self.breaking {
        BumpLevel::Major
    } else {
        match self.commit_type.as_str() {
            "feat" => BumpLevel::Minor,
            "fix" | "perf" | ... => BumpLevel::Patch,
            _ => BumpLevel::None,
        }
    }
}
```

## Version Bump Implementation

```rust
pub fn bump_version(current: &Version, level: BumpLevel) -> Version {
    match level {
        BumpLevel::Major => Version::new(current.major + 1, 0, 0),
        BumpLevel::Minor => Version::new(current.major, current.minor + 1, 0),
        BumpLevel::Patch => Version::new(current.major, current.minor, current.patch + 1),
        BumpLevel::None => current.clone(),
    }
}
```

Note: Minor and Major bumps reset lower components to zero.

## Dependency Bumps

When a crate's dependency is updated, it gets **at least a Patch bump**:

```rust
let dep_bump = if own_bump > BumpLevel::Patch {
    own_bump  // Use commits' bump level if higher
} else {
    BumpLevel::Patch  // Minimum patch for dependency update
};
```

### Example

`apollo-cache` releases `0.1.0 → 0.2.0` (minor bump).

`apollo-cache-memory` depends on `apollo-cache`:
- If it has no commits: Patch bump (`0.1.0 → 0.1.1`)
- If it has `fix:` commits: Patch bump (`0.1.0 → 0.1.1`)
- If it has `feat:` commits: Minor bump (`0.1.0 → 0.2.0`)
- If it has `feat!:` commits: Major bump (`0.1.0 → 1.0.0`)

## Finding Relevant Commits

### Since Last Tag

Commits are retrieved since the last release tag:

```bash
git log apollo-cache-v0.1.0..HEAD
```

If no tag exists (first release), commits are retrieved differently (recent history).

### Scope Filtering

Commits with a scope are filtered by crate name:

```rust
fn affects_crate(&self, crate_name: &str) -> bool {
    if let Some(scope) = &self.scope {
        scope == crate_name || scope.contains(crate_name)
    } else {
        // Unscoped commits might affect any crate
        true
    }
}
```

**Best practice**: Always use scopes to clearly indicate which crate a commit affects.

## Pre-1.0 Semantics

For versions `0.x.y`, semantic versioning treats:
- Minor bumps as potentially breaking
- The API is considered unstable

Release Planner doesn't treat pre-1.0 versions specially - breaking changes still require `!` marker.

## Examples

### First Release

No previous tag exists:
```
Current: 0.1.0 (from Cargo.toml)
Commits: feat: initial implementation

Result: 0.1.0 → 0.2.0 (minor)
```

### Bug Fix Release

```
Current: 1.2.3
Last tag: crate-v1.2.3
Commits since tag:
  - fix: handle null input
  - fix: correct error message

Result: 1.2.3 → 1.2.4 (patch)
```

### Feature Release

```
Current: 1.2.3
Last tag: crate-v1.2.3
Commits since tag:
  - feat: add batch processing
  - fix: improve error handling
  - docs: update README

Result: 1.2.3 → 1.3.0 (minor)
```

### Breaking Change Release

```
Current: 1.2.3
Last tag: crate-v1.2.3
Commits since tag:
  - feat!: redesign public API
  - feat: add new method
  - fix: handle edge case

Result: 1.2.3 → 2.0.0 (major)
```

### Dependency Update Only

```
Crate: apollo-cache-memory
Current: 0.3.5
No commits since last tag
Dependency apollo-cache updated: 0.3.0 → 0.4.0

Result: 0.3.5 → 0.3.6 (patch, dependency update)
```
