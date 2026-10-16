# Release Branches

The workspace uses a **CI-driven release branch workflow** with optional release candidates (RCs).

## Quick Start

```bash
# 1. Start a release (creates release branch, CI creates prep branch + PR)
just release-start apollo-errors

# 2. (Optional) Create an RC for testing
# Go to Actions → Release RC → Run workflow

# 3. If fixes needed, cherry-pick to release branch
git checkout release/jolly-farmer
git cherry-pick <fix-commit>
git push
# CI updates prep branch automatically

# 4. Merge the prep PR, then run the Release Ship workflow
```

## Workflow Overview

```mermaid
flowchart LR
    A[Prepare Release] --> B[Prep branch + PR created]
    B --> C{Need RC?}
    C -->|Yes| D[Run RC workflow]
    D --> E[Test RC]
    E --> F{Fixes needed?}
    F -->|Yes| G[Cherry-pick fixes]
    G --> B
    F -->|No| H[Merge Prep PR]
    C -->|No| H
    H --> I[Run the ship workflow]
```

## Branch Structure

When you prepare a release for `apollo-errors` version `0.2.0`:

| Branch | Purpose | Created By |
|--------|---------|------------|
| `release/jolly-farmer` | Main release branch, source of truth | `release start` |
| `release/jolly-farmer-prep` | Prep branch: final versions and changelog | CI (automatic) |
| `release/jolly-farmer-rc` | RC version for testing | `release rc` (manual) |

**Key insight**: You work with the main release branch. CI maintains the prep branch. RC is optional and manually triggered.

## Step 1: Start a Release

```bash
just release-start apollo-errors
```

Or with a specific version:

```bash
apollo-build-tools release start apollo-errors --version=0.2.0
```

### What Happens

1. **`release start`** creates and pushes: `release/jolly-farmer`
2. **CI** (`release-prep.yml`) automatically:
   - Creates `release/jolly-farmer-prep` with version bumps and changelog
   - Opens a PR from prep → release branch

## Step 2: RC Testing (Optional)

If you want to publish an RC for external testing:

```bash
# Trigger the RC workflow (interactive selection)
apollo-build-tools release rc

# Or specify the branch
apollo-build-tools release rc release/jolly-farmer
```

The workflow:
1. Creates/resets `release/jolly-farmer-rc` with `-rc.N` versions
2. Runs CI on the RC branch
3. **Only if CI passes**: Pushes RC tags (e.g., `apollo-errors@0.2.0-rc.1`)

This ensures broken RC releases are never tagged - CI must pass first.

### Testing RC Versions

Consumers can depend on the RC tag:

```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors@0.2.0-rc.1" }
```

### Fixing Bugs

Fix on main first (if applicable), then cherry-pick to the release branch:

```bash
git checkout main
git commit -m "fix(errors-core): handle edge case"
git push

git checkout release/jolly-farmer
git cherry-pick <commit-hash>
git push
```

**CI automatically** updates the prep branch with your fix.

To create a new RC with the fix, run the RC workflow again.

## Step 3: Curate the Changelog (Optional)

```bash
git checkout release/jolly-farmer-prep
# Edit CHANGELOG.md
git commit -m "docs: curate changelog"
git push
```

Your edits are preserved through subsequent CI updates (smart merge).

## Step 4: Publish

1. **Merge the prep PR** via GitHub UI
2. **Trigger the ship workflow**:
   ```bash
   apollo-build-tools release ship
   ```
   Or manually via GitHub Actions → Release Ship → Run workflow

The workflow:
- Runs CI with the release tags
- Pushes final git tags
- Creates GitHub releases with changelog content

## Step 5: Merge back

The release app squash-merges the merge-back PR once `main`'s required checks pass on the
commit it pushed; if anyone else pushes to it, it needs normal review. It comes from
`reconcile/<name>`, with `main` already merged in and the release's changesets removed. This
brings:
- Version bumps to main
- Curated changelog updates
- Re-pinned dependencies
- Any cherry-picked fixes

When it merges, `release-cleanup.yml` deletes the release's branches, keeping any that
holds commits no release tag covers.

## Aborting a Release

If you need to abandon a release, use the abort command:

```bash
apollo-build-tools release abort release/jolly-farmer
```

This will:
1. Delete the main release branch
2. Delete the RC branch
3. Delete the prep branch
4. Any open PRs will be automatically closed by GitHub

You can preview what will be deleted with `--dry-run`:

```bash
apollo-build-tools release abort release/jolly-farmer --dry-run
```

## Best Practices

1. **Work on the release branch**: Push fixes there, let CI handle RC/prep branches
2. **Fix bugs on main first**: Then cherry-pick to the release branch
3. **Don't edit RC branch directly**: It's reset on each push to release branch
4. **Curate early**: Start editing the changelog on the prep branch anytime
5. **Keep releases focused**: Don't add unrelated changes during RC phase
