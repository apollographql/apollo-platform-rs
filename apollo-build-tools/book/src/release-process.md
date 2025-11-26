# Release Process

This page describes the complete release process from development to published release.

## Overview

```mermaid
flowchart LR
    A[Develop] --> B[Open PR]
    B --> C[Merge]
    C --> D[Release]

    A -.- A1[conventional<br/>commits]
    B -.- B1[CI validates<br/>commits]
    C -.- C1[to main]
    D -.- D1[via GitHub<br/>Actions]
```

## Step 1: Development

Make changes using conventional commits:

```bash
git checkout -b feature/add-cache-ttl

# Make changes...

git commit -m "feat(apollo-cache): add TTL support for cache entries"
git commit -m "test(apollo-cache): add TTL expiration tests"
```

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

## Step 4: Trigger Release

Releases are triggered manually via GitHub Actions:

1. Go to **Actions** → **Release** workflow
2. Click **Run workflow**
3. Enter the crate name to release (e.g., `apollo-cache`)
4. Optionally enable **dry run** to preview without changes
5. Click **Run workflow**

### What Happens During Release

```mermaid
flowchart TD
    subgraph plan["1. Generate Release Plan"]
        P1[Analyze commits since last tag]
        P2[Determine version bumps]
        P3[Find dependent crates needing updates]
        P4[Sort in topological order]
        P1 --> P2 --> P3 --> P4
    end

    subgraph validate["2. Validate Breaking Changes"]
        V1[Run cargo-semver-checks against last tag]
        V2[Verify breaking changes marked with !]
        V1 --> V2
    end

    subgraph execute["3. Execute Release"]
        E1[Update version in Cargo.toml]
        E2[Update dependency versions in dependents]
        E3[Generate changelog entry]
        E1 --> E2 --> E3
    end

    subgraph git["4. Create Git Artifacts"]
        G1[Commit all changes]
        G2[Create tags]
        G3[Push to main]
        G1 --> G2 --> G3
    end

    subgraph github["5. Create GitHub Releases"]
        H1[Create release for each tag]
        H2[Include changelog as release notes]
        H1 --> H2
    end

    plan --> validate --> execute --> git --> github
```

## Release Plan Example

When releasing `apollo-cache` with a new feature:

```
Release Plan

1. apollo-cache 0.1.0 → 0.2.0 (minor: 2 new feature(s)) ←
   - feat(apollo-cache): add TTL support for cache entries
   - feat(apollo-cache): add cache statistics

2. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)

3. apollo-cache-redis 0.1.0 → 0.1.1 (patch: dependency update)

Total: 3 crate(s) to release
```

### Why Are Dependents Included?

When `apollo-cache` changes:
- `apollo-cache-memory` depends on `apollo-cache`
- Its Cargo.toml needs the updated version
- Even without its own changes, it gets a patch bump

This ensures all version references stay in sync.

## Generated Artifacts

### Git Tags

Each crate gets a tag:
```
apollo-cache-v0.2.0
apollo-cache-memory-v0.1.1
apollo-cache-redis-v0.1.1
```

### Commit Message

```
release: apollo-cache and 2 dependent(s)

Released crates:
- apollo-cache 0.1.0 → 0.2.0
- apollo-cache-memory 0.1.0 → 0.1.1
- apollo-cache-redis 0.1.0 → 0.1.1
```

### Changelogs

Each crate gets a `CHANGELOG.md` entry:

```markdown
## [0.2.0] - 2025-01-15

### Features
- Add TTL support for cache entries (#123)
- Add cache statistics (#124)
```

### GitHub Releases

A GitHub release is created for each crate with the changelog as release notes.

## Dry Run

To preview a release without making changes:

```bash
just release-dry-run apollo-cache
```

Or in GitHub Actions, check the "dry run" option.

## Local Testing

For testing the release process locally:

```bash
# Generate plan only
just release-plan apollo-cache

# Execute release (creates commits and tags locally)
just release apollo-cache

# Note: This doesn't push or create GitHub releases
# Use git reset to undo if testing
```

## Rollback

If a release needs to be rolled back:

1. **Delete the GitHub releases** for the affected crates
2. **Delete the git tags**:
   ```bash
   git tag -d apollo-cache-v0.2.0
   git push origin :refs/tags/apollo-cache-v0.2.0
   ```
3. **Revert the release commit**:
   ```bash
   git revert <commit-hash>
   ```

## Best Practices

1. **Release often**: Small, frequent releases are easier to manage
2. **Review the plan**: Always check the release plan before executing
3. **Use dry run**: Preview releases in CI before committing
4. **Group related changes**: Release dependent crates together
5. **Communicate breaking changes**: Use clear commit messages and changelog entries
