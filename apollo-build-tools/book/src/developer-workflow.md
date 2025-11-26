# Developer Workflow

This page covers the day-to-day workflow for developing in the apollo-platform-rs workspace.

## Overview

```mermaid
flowchart LR
    A[Create Branch] --> B[Make Changes]
    B --> C[Unpin Deps if needed]
    C --> D[Open PR]
    D --> E[CI Validates]
    E --> F[Merge]
```

## Starting a New Feature

### 1. Create a Feature Branch

```bash
git checkout main
git pull origin main
git checkout -b feature/add-cache-ttl
```

### 2. Make Your Changes

Edit the code as needed. Use conventional commits:

```bash
# Feature addition
git commit -m "feat(apollo-cache): add TTL support for cache entries"

# Bug fix
git commit -m "fix(apollo-cache): handle expired entries correctly"

# Breaking change
git commit -m "feat(apollo-cache)!: change Cache trait signature"
```

### 3. Working with Dependencies

If your change **only modifies a single crate** and doesn't require changes from other workspace crates, you're done with the code changes.

If your change **requires unreleased changes from another workspace crate**, you need to unpin that dependency. See [Dependency Pinning](./dependency-pinning.md) for details.

**Example**: You're adding a feature to `apollo-errors` that uses a new API from `apollo-errors-core` that hasn't been released yet:

```bash
# 1. First, make changes to apollo-errors-core
cd apollo-errors/crates/apollo-errors-core
# ... edit code ...
git commit -m "feat(apollo-errors-core): add ErrorContext trait"

# 2. Unpin the dependency in apollo-errors
cd ../apollo-errors
# Edit Cargo.toml to use path instead of git+tag
git commit -m "chore(apollo-errors): unpin apollo-errors-core for new ErrorContext"

# 3. Now make changes to apollo-errors that use the new API
# ... edit code ...
git commit -m "feat(apollo-errors): implement ErrorContext for all error types"
```

### 4. Open a Pull Request

```bash
git push -u origin feature/add-cache-ttl
```

Create a PR on GitHub. The title should follow conventional commit format:

```
feat(apollo-cache): add TTL support for cache entries
```

### 5. CI Validation

CI automatically runs:

- **Commit validation**: All commits must follow conventional format
- **Breaking change check**: cargo-semver-checks runs on modified crates
- **Build & test**: Full build and test suite
- **Documentation**: Docs must build without warnings

### 6. Merge and Release

After approval, merge the PR. Your changes are now on `main`.

When ready to release, follow the [Release Process](./release-process.md).

## Commit Message Guidelines

### Format

```
type(scope): description

[optional body]

[optional footer]
```

### Types

| Type | Description | Version Bump |
|------|-------------|--------------|
| `feat` | New feature | Minor |
| `fix` | Bug fix | Patch |
| `docs` | Documentation only | Patch |
| `style` | Formatting, no code change | Patch |
| `refactor` | Code restructuring | Patch |
| `perf` | Performance improvement | Patch |
| `test` | Adding tests | Patch |
| `chore` | Maintenance tasks | Patch |
| `build` | Build system changes | Patch |
| `ci` | CI configuration | Patch |

### Breaking Changes

Mark breaking changes with `!`:

```bash
feat(apollo-cache)!: change Cache trait signature
```

Or include `BREAKING CHANGE:` in the body:

```bash
git commit -m "feat(apollo-cache): change Cache trait signature

BREAKING CHANGE: The Cache trait now requires a lifetime parameter."
```

### Scope

The scope should be the crate name without the `apollo-` prefix when unambiguous:

```bash
feat(cache): add TTL support          # apollo-cache
fix(errors-core): handle edge case    # apollo-errors-core
```

## Working Across Multiple Crates

When your feature spans multiple crates:

1. **Start with the lowest-level crate** (the one with no workspace dependencies)
2. **Unpin dependencies as you go up** the dependency chain
3. **Keep related commits together** in the same PR when possible

### Example: Adding a Feature Across the Stack

```bash
# 1. Add to apollo-errors-core (lowest level)
git commit -m "feat(errors-core): add severity levels"

# 2. Unpin and add to apollo-errors-derive
# Edit apollo-errors-derive/Cargo.toml to use path dep
git commit -m "chore(errors-derive): unpin apollo-errors-core"
git commit -m "feat(errors-derive): generate severity from attributes"

# 3. Unpin and add to apollo-errors
# Edit apollo-errors/Cargo.toml to use path deps
git commit -m "chore(errors): unpin apollo-errors-core and apollo-errors-derive"
git commit -m "feat(errors): expose severity in error formatting"
```

## Testing Your Changes

### Run Tests

```bash
# Test a specific crate
cargo test -p apollo-cache

# Test all crates
cargo test --workspace
```

### Check Formatting

```bash
cargo fmt --all -- --check
```

### Run Clippy

```bash
cargo clippy --all-targets --all-features -- -D warnings
```

### Build Documentation

```bash
cargo doc --no-deps --all-features
```

## Reviewing Release Plans

Before a release, preview what would happen:

```bash
# See the release plan for your crate
apollo-build-tools release plan apollo-cache

# Or use just
just release-plan apollo-cache
```

This shows:
- Which crates will be released
- Version changes for each crate
- The reason for each version bump
- Whether unpinned dependencies will be re-pinned

## Common Scenarios

### Scenario 1: Simple Bug Fix

```bash
git checkout -b fix/cache-memory-leak
# ... make fix ...
git commit -m "fix(apollo-cache): prevent memory leak in LRU eviction"
git push -u origin fix/cache-memory-leak
# Open PR, merge after review
```

### Scenario 2: Feature Using Unreleased Dependency

```bash
git checkout -b feature/error-context

# 1. Add feature to core
# ... edit apollo-errors-core ...
git commit -m "feat(errors-core): add ErrorContext trait"

# 2. Unpin in consumer
# Edit apollo-errors/Cargo.toml: change git+tag to path
git commit -m "chore(errors): unpin apollo-errors-core"

# 3. Use the feature
# ... edit apollo-errors ...
git commit -m "feat(errors): implement ErrorContext for all types"

git push -u origin feature/error-context
# Open PR, merge after review
```

### Scenario 3: Breaking Change

```bash
git checkout -b breaking/cache-trait-v2

# ... make breaking change ...
git commit -m "feat(apollo-cache)!: redesign Cache trait for async support

BREAKING CHANGE: Cache trait now uses async methods. All implementations
must be updated to use async fn instead of fn."

git push -u origin breaking/cache-trait-v2
# Open PR - CI will verify breaking change is marked
```

## Next Steps

- Learn about [Dependency Pinning](./dependency-pinning.md) in detail
- Understand the [Release Process](./release-process.md)
- See all commands in the [CLI Reference](./cli-reference.md)
