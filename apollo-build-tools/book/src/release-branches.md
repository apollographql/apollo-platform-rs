# Release Branches

The workspace uses a **CI-driven release branch workflow** with release candidates (RCs). This provides a streamlined process for testing and validating releases with minimal manual intervention.

## Quick Start

```bash
# 1. Prepare a release (creates branches + PR)
just release-prepare apollo-errors

# 2. CI automatically updates RC/final branches when you push fixes
git checkout release/apollo-errors-v0.2.0
git cherry-pick <fix-commit>
git push

# 3. Merge the final PR when ready to publish
# CI will tag and publish the release
```

## Workflow Overview

```mermaid
flowchart LR
    A[Prepare Release] --> B[Push Fixes]
    B --> C{More fixes?}
    C -->|Yes| B
    C -->|No| D[Merge Final PR]
    D --> E[CI Publishes]
```

The release workflow is designed to be simple for users while CI handles the complexity:

1. **Prepare**: Creates the main release branch and pushes it to origin
2. **CI Setup**: CI automatically creates RC/final branches and opens the final PR
3. **Iterate**: Push fixes to release branch, CI updates RC/final automatically
4. **Publish**: Merge the final PR, CI tags and publishes

## Branch Structure

When you prepare a release for `apollo-errors` version `0.2.0`:

| Branch | Purpose | Who Updates It |
|--------|---------|----------------|
| `release/apollo-errors-v0.2.0` | Main release branch, source of truth | You (cherry-picks, fixes) |
| `release/apollo-errors-v0.2.0-rc` | RC version with bumped versions | CI (reset on each push) |
| `release/apollo-errors-v0.2.0-final` | Final version with curated changelog | CI (merged on each push) |

**Key insight**: You only work with the main release branch. CI maintains the RC and final branches automatically.

## Step 1: Prepare a Release

```bash
just release-prepare apollo-errors
```

Or with a specific version:

```bash
apollo-build-tools release prepare apollo-errors --version=0.2.0
```

### What Gets Created

The `release prepare` command:
- Calculates the next version based on conventional commits (or uses the specified version)
- Determines which crates need to release together (unpinned dependencies)
- Creates and pushes the main release branch: `release/apollo-errors-v0.2.0`

When CI detects the new release branch, it automatically:
- Creates the RC branch: `release/apollo-errors-v0.2.0-rc` (with version bumps and changelog rollup)
- Creates the final branch: `release/apollo-errors-v0.2.0-final` (with final versions and changelog rollup)
- Creates a PR from the final branch to the release branch

## Step 2: Testing and Fixing

### If Bugs Are Found

Fix on main first (if applicable), then cherry-pick to the release branch:

```bash
git checkout main
git commit -m "fix(errors-core): handle edge case in formatting"
git push

git checkout release/apollo-errors-v0.2.0
git cherry-pick <commit-hash>
git push
```

**That's it!** When you push to the release branch, CI automatically:

1. **Resets the RC branch** with:
   - Fresh version bumps to next `-rc.N`
   - Rolled up changelog entries

2. **Updates the final branch** by:
   - Merging your fix into the final branch
   - Smart-merging new changelog entries (preserving your edits)

### Testing RC Versions

Other projects can test the RC by depending on the RC branch:

```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", branch = "release/apollo-errors-v0.2.0-rc" }
```

Or after CI publishes an RC tag:

```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-v0.2.0-rc.1" }
```

## Step 3: Curate the Changelog (Optional)

While testing, you can curate the changelog on the final branch:

```bash
git checkout release/apollo-errors-v0.2.0-final
# Edit CHANGELOG.md
git commit -m "docs: curate changelog"
git push
```

Your edits will be preserved through subsequent CI updates (smart merge).

### Curation Tips

```markdown
## [0.2.0] - 2025-01-15

### Features
- **New Error Context API** - Add `ErrorContext` trait for rich error metadata (#123)
  - Supports nested contexts
  - Integrates with `miette` for pretty printing

### Bug Fixes
- Handle edge case in error formatting (#125)
```

## Step 4: Publish

When ready for the final release, simply merge the final PR that was created during preparation.

When the PR is merged, CI:
1. Creates final git tags (`apollo-errors-v0.2.0`, etc.)
2. Creates GitHub releases with curated changelogs
3. Publishes to crates.io (if configured)
4. Opens a reconciliation PR to merge the release branch to `main`

## Step 5: Reconciliation

Review and merge the reconciliation PR to complete the release. This brings:
- Version bumps to main
- Curated changelog updates
- Re-pinned dependencies
- Any cherry-picked fixes

## Complete Example Flow

### Day 1: Start Release

```bash
just release-prepare apollo-errors
# Creates branches and PR
```

### Day 2-3: Testing and Bug Fixes

Bug found! Fix it:

```bash
git checkout main
git commit -m "fix(errors-core): handle edge case"
git push

git checkout release/apollo-errors-v0.2.0
git cherry-pick <hash>
git push
# CI updates -rc and -final branches
```

### Day 4: Curate and Publish

```bash
# Optional: curate changelog
git checkout release/apollo-errors-v0.2.0-final
# Edit CHANGELOG.md
git commit -m "docs: curate release notes"
git push

# Merge the final PR via GitHub UI
# CI publishes the release
```

### Day 5: Complete

```bash
# Merge reconciliation PR to main
# Release complete!
```

## Aborting a Release

If you need to abandon a release, use the abort command:

```bash
apollo-build-tools release abort release/apollo-errors-v0.2.0
```

This will:
1. Delete the main release branch
2. Delete the RC branch
3. Delete the final branch
4. Any open PRs will be automatically closed by GitHub

You can preview what will be deleted with `--dry-run`:

```bash
apollo-build-tools release abort release/apollo-errors-v0.2.0 --dry-run
```

## Best Practices

1. **Work on the release branch**: Push fixes there, let CI handle RC/final branches
2. **Fix bugs on main first**: Then cherry-pick to the release branch
3. **Don't edit RC branch directly**: It's reset on each push to release branch
4. **Curate early**: Start editing the changelog on the final branch anytime
5. **Keep releases focused**: Don't add unrelated changes during RC phase
