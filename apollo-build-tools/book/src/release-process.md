# Release Process

This page describes the complete release process from development to published release.

## Overview

The release process in this workspace uses:
- A **pinned dependency model** where crates only release together when explicitly required (see [Dependency Pinning](./dependency-pinning.md))
- A **CI-driven release branch workflow** with release candidates (RCs) for testing before finalizing

```mermaid
flowchart LR
    A[Develop] --> B[Open PR]
    B --> C[Merge to main]
    C --> D[Prepare Release]
    D --> E[Test/Fix]
    E --> F[Merge Final PR]
    F --> G[Reconcile to Main]
```

## Step 1: Development

Make changes using conventional commits:

```bash
git checkout -b feature/add-cache-ttl

# Make changes...

git commit -m "feat(apollo-cache): add TTL support for cache entries"
git commit -m "test(apollo-cache): add TTL expiration tests"
```

### Working with Dependencies

If your change requires unreleased code from another workspace crate, you must **unpin** that dependency:

```bash
# 1. Edit Cargo.toml to change from git+tag to path
# Before: apollo-cache = { git = "...", tag = "apollo-cache-v0.1.0" }
# After:  apollo-cache = { path = "../apollo-cache" }

# 2. Commit the unpin
git commit -m "chore(cache-memory): unpin apollo-cache for TTL feature"

# 3. Now use the unreleased feature
git commit -m "feat(cache-memory): use new TTL API from apollo-cache"
```

This signals that the two crates must release together.

### Breaking Changes

If your change breaks the public API:

```bash
git commit -m "feat(apollo-cache)!: change Cache trait signature"
```

## Step 2: Open Pull Request

Push your branch and open a PR:

```bash
git push -u origin feature/add-cache-ttl
```

### CI Validation

The PR triggers automated checks:

1. **Commit Validation**: All commits must follow conventional format
2. **Breaking Change Check**: cargo-semver-checks runs on modified crates
3. **Build & Test**: Full build and test suite
4. **Documentation**: Docs must build without warnings

If cargo-semver-checks detects breaking changes but no commits have `!`, the PR fails.

## Step 3: Merge to Main

After approval, merge the PR. The commits are now on `main` and ready for release.

## Step 4: Prepare Release

When ready to release, prepare the release:

```bash
just release-prepare apollo-errors
```

Or with a specific version:

```bash
apollo-build-tools release prepare apollo-errors --version=0.2.0
```

The tooling automatically:
- Calculates the next version based on conventional commits
- Determines which other crates need to release (unpinned dependencies)
- Creates three branches:
  - `release/apollo-errors-v0.2.0` (main release branch)
  - `release/apollo-errors-v0.2.0-rc` (RC version)
  - `release/apollo-errors-v0.2.0-final` (final version)
- Creates a PR from the final branch to the release branch

See [Release Branches](./release-branches.md) for detailed workflow documentation.

## Step 5: RC Testing

### Testing RC Versions

Consumers can depend on the RC branch:

```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", branch = "release/apollo-errors-v0.2.0-rc" }
```

Or after CI publishes an RC tag:

```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-v0.2.0-rc.1" }
```

### Fix Issues

If bugs are found during RC testing:

```bash
# Fix on main first
git checkout main
git commit -m "fix(errors-core): handle edge case"
git push

# Cherry-pick to release branch
git checkout release/apollo-errors-v0.2.0
git cherry-pick <commit-hash>
git push
```

**CI automatically:**
- Resets the RC branch with fresh version bumps
- Updates the final branch with your fix (smart-merging changelogs)

## Step 6: Curate and Publish

### Curate the Changelog (Optional)

```bash
git checkout release/apollo-errors-v0.2.0-final
# Edit CHANGELOG.md
git commit -m "docs: curate release notes"
git push
```

Your edits are preserved through subsequent CI updates.

### Publish

When the RC is stable, merge the final PR via the GitHub UI.

### What Happens on Merge

When the PR is merged, CI:
1. Creates final git tags (`apollo-errors-v0.2.0`, etc.)
2. Creates GitHub releases with curated changelogs
3. Publishes to crates.io (if configured)
4. Opens a reconciliation PR to merge the release branch to `main`

## Step 7: Reconciliation

The **Reconciliation PR** merges the release branch back into `main`:

**Always review and merge the Reconciliation PR** to complete the release. This ensures:
- Version bumps are on main
- Curated changelog updates are on main
- Re-pinned dependencies are on main
- Any cherry-picked fixes are on main

## Release Plan Algorithm

The release plan is determined by two factors:

1. **Changes**: Crates with commits since their last release tag
2. **Unpinned Dependencies**: Crates with path dependencies to crates being released

### Example 1: Independent Release

```
apollo-cache has: feat(cache): add statistics API
apollo-cache-memory depends on cache via: git+tag (pinned)
```

**Result**: Only `apollo-cache` releases:
```
1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)

Total: 1 crate to release
```

`apollo-cache-memory` stays on the previous version and continues using the pinned `apollo-cache-v0.1.0`.

### Example 2: Coordinated Release

```
apollo-cache has: feat(cache): add TTL trait
apollo-cache-memory has:
  - Unpinned dep to apollo-cache (path)
  - feat(cache-memory): implement TTL trait
```

**Result**: Both release together:
```
1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)
2. apollo-cache-memory 0.1.0 → 0.2.0 (minor: new feature)

Total: 2 crates to release
```

After release, `apollo-cache-memory`'s dependency is re-pinned to `apollo-cache-v0.2.0`.

### Example 3: Dependency-Only Bump

```
apollo-cache has: fix(cache): handle edge case
apollo-cache-memory has:
  - Unpinned dep to apollo-cache (path)
  - No own commits
```

**Result**: Both release:
```
1. apollo-cache 0.1.0 → 0.1.1 (patch: bug fix)
2. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)

Total: 2 crates to release
```

## Generated Artifacts

### Git Tags

Each crate gets a tag:
```
apollo-cache-v0.2.0
apollo-cache-memory-v0.2.0
```

### Cargo.toml Updates

After release, **all** unpinned dependencies to the released crates are re-pinned:

```toml
# Before release (in any crate with unpinned dep)
apollo-cache = { path = "../apollo-cache" }

# After release
apollo-cache = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-cache-v0.2.0" }
```

### Changelogs

Each crate gets a `CHANGELOG.md` entry:

```markdown
## [0.2.0] - 2025-01-15

### Features
- Add TTL support for cache entries (#123)
```

### GitHub Releases

A GitHub release is created for each crate with the changelog as release notes.

## Preview Release Plan

Before preparing a release, preview what would be released:

```bash
just release-plan apollo-cache
```

## Rollback

If a release needs to be rolled back:

1. **Delete the GitHub releases** for the affected crates
2. **Delete the git tags**:
   ```bash
   git tag -d apollo-cache-v0.2.0
   git push origin :refs/tags/apollo-cache-v0.2.0
   ```
3. **Revert the release commit** (if already merged to main):
   ```bash
   git revert <commit-hash>
   ```

## Best Practices

1. **Keep dependencies pinned**: Only unpin when you actually need unreleased changes
2. **Curate changelogs early**: Start editing as soon as the release is prepared
3. **Test RCs thoroughly**: That's what they're for
4. **Review the plan**: Always preview before preparing a release
5. **Merge Reconciliation PRs promptly**: Keep main up to date
6. **Communicate breaking changes**: Use clear commit messages and changelog entries
