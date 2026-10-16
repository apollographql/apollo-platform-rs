# Release Process

This page describes the complete release process from development to published release.

## Overview

The release process in this workspace uses:
- A **pinned dependency model** where crates only release together when explicitly required (see [Dependency Pinning](./dependency-pinning.md))
- A **CI-driven release branch workflow** with release candidates (RCs) for testing before finalizing

```mermaid
flowchart TB
    subgraph start [Start Release]
        A[release start] --> B[CI creates prep branch + PR]
    end

    subgraph iterate [Iterate Until Ready]
        C{Need fixes?}
        C -->|Yes| D[Cherry-pick to release branch]
        D --> E[CI updates prep branch]
        E --> F{Test with RC?}
        F -->|Yes| G[release rc]
        G --> H[CI runs tests, then tags RC]
        H --> C
        F -->|No| C
    end

    subgraph ship [Ship Release]
        direction TB
        I[Merge prep PR]
        I --> J[release ship]
        J --> K[CI creates tags + GitHub releases]
        K --> L[Release app merges merge-back PR]
    end

    start --> iterate
    C -->|No| ship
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
# Before: apollo-cache = { git = "...", tag = "apollo-cache@0.1.0" }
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

## Step 4: Start Release

When ready to release, start the release:

```bash
just release-start apollo-errors
```

Or with a specific version:

```bash
apollo-build-tools release start apollo-errors --version=0.2.0
```

The tooling:
- Calculates the next version based on conventional commits
- Determines which other crates need to release (unpinned dependencies)
- Creates and pushes `release/jolly-farmer` (main release branch)

**CI then automatically:**
- Creates `release/jolly-farmer-prep` (prep branch with version bumps and changelog)
- Opens a PR from the prep branch to the release branch

## Step 5: Cherry-Pick Fixes (If Needed)

Before merging the prep PR, you can add fixes to the release by cherry-picking commits to the release branch.

### Using Mergify (Recommended)

Add a comment on the merged PR with the backport command:

```
@mergifyio backport release/jolly-farmer
```

Mergify will automatically create a backport PR targeting the release branch.

### Manual Cherry-Pick

Alternatively, cherry-pick manually:

```bash
# Fix on main first (so the fix is also on main)
git checkout main
git commit -m "fix(errors-core): handle edge case"
git push

# Cherry-pick to the release branch
git checkout release/jolly-farmer
git cherry-pick <commit-hash>
git push
```

**CI automatically** updates the prep branch and PR with your fix:
- Version bumps are recalculated if needed
- New changelog entries are added (smart-merged to preserve manual edits)
- The prep PR is updated and ready for further curation

You can repeat this process as many times as needed before merging the prep PR.

## Step 6: RC Testing (Optional)

If you want to publish an RC for external testing before finalizing:

```bash
apollo-build-tools release rc
```

This triggers the RC workflow which:
1. Creates the RC branch with `-rc.N` versions
2. Runs CI on the RC branch
3. **Only if CI passes**: Creates and pushes RC tags (e.g., `apollo-errors@0.2.0-rc.1`)

### Testing RC Versions

Consumers reference an RC like any pre-release version on crates.io:

```toml
apollo-errors = "0.2.0-rc.1"
```

Cargo does not resolve pre-release versions automatically — the version must be specified exactly.

### Creating More RCs

If bugs are found during RC testing:
1. Cherry-pick fixes to the release branch (Step 5)
2. Run `release rc` again to create the next RC (e.g., `-rc.2`)

## Step 7: Curate and Publish

### Curate the Changelog (Optional)

```bash
git checkout release/jolly-farmer-prep
# Edit CHANGELOG.md
git commit -m "docs: curate release notes"
git push
```

Your edits are preserved through subsequent CI updates.

### Publish

When ready, merge the prep PR via the GitHub UI, then trigger the ship workflow:

```bash
apollo-build-tools release ship
```

Or manually via **Actions → Release Ship → Run workflow**.

The workflow:
1. Creates final git tags (`apollo-errors@0.2.0`, etc.)
2. Creates GitHub releases with curated changelogs

## Step 8: Merge back

The **merge-back PR** merges the release branch back into `main`. It is opened from
`reconcile/<name>`, which is the release branch with `main` merged in and the release's
changesets removed, so a fix cherry-picked into the release doesn't leave its changeset on
`main`.

The release app squash-merges the merge-back PR once `main`'s required checks pass on the
commit it pushed (`release-merge-back.yml`). This puts the version bumps, curated
changelogs, re-pinned dependencies and cherry-picked fixes on main.

If a required check fails or the PR conflicts with `main`, the PR stays open and the
workflow run fails, naming the check or the conflict and what to do next. If anyone else
pushes to `reconcile/<name>`, the PR needs normal review and a person's merge.

The next release plan skips `main` commits the release cherry-picked, so a fix that already
shipped doesn't trigger another release.

Once the merge-back PR merges, `release-cleanup.yml` deletes the release's branches. If a
branch holds commits no release tag covers, it's kept and the run fails, listing them; see
[`release ci cleanup`](cli-reference.md#release-ci-cleanup-ci-only).

### If the merge-back conflicts

The merge-back PR is opened by the ship workflow's **Merge Back** job, after the GitHub
releases are created. If `main` has changed the same lines as the release branch, merging it
into the reconcile branch conflicts. The Merge Back job then fails, but the release itself is
already published and the docs still publish. The job's error lists the conflicting files.
Finish the merge-back from any checkout:

```bash
git fetch origin
git switch -c reconcile/<name> origin/release/<name>
git merge origin/main        # resolve the conflicts, then commit
git push -u origin reconcile/<name>
```

Start from `origin/release/<name>`, not a local `release/<name>`: a local copy may predate the
prep PR and miss its version bumps and changelogs.

Then re-run the Merge Back job, or run `apollo-build-tools release ci merge-back release/<name>`.
It picks up the pushed `reconcile/<name>`, removes the release's changesets and opens the PR.
Because it holds commits the release app didn't push, the release app won't merge it: the PR
needs normal review and merge.

## Release Plan Algorithm

The release plan is determined by two factors:

1. **Changes**: Crates with commits since their last release tag
2. **Unpinned Dependencies**: Crates with path dependencies to crates being released

### Example 1: Independent Release

```
apollo-cache has: feat(cache): add statistics API
apollo-cache-memory depends on cache via: path + version (pinned)
```

**Result**: Only `apollo-cache` releases:
```
1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)

Total: 1 crate to release
```

`apollo-cache-memory` stays on the previous version.

### Example 2: Coordinated Release

```
apollo-cache has: feat(cache): add TTL trait
apollo-cache-memory has:
  - Unpinned dep to apollo-cache (path, no version)
  - feat(cache-memory): implement TTL trait
```

**Result**: Both release together:
```
1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)
2. apollo-cache-memory 0.1.0 → 0.2.0 (minor: new feature)

Total: 2 crates to release
```

After release, `apollo-cache-memory`'s workspace entry gains `version = "0.2.0"`.

### Example 3: Dependency-Only Bump

```
apollo-cache has: fix(cache): handle edge case
apollo-cache-memory has:
  - Unpinned dep to apollo-cache (path, no version)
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
apollo-cache@0.2.0
apollo-cache-memory@0.2.0
```

### Cargo.toml Updates

After release, unpinned workspace dependencies are pinned by adding a `version` field:

```toml
# Before release — in [workspace.dependencies]:
apollo-cache = { path = "apollo-cache/crates/apollo-cache" }

# After release — in [workspace.dependencies]:
apollo-cache = { path = "apollo-cache/crates/apollo-cache", version = "0.2.0" }
```

Individual crates always declare the dependency as `{ workspace = true }` and inherit the version from the workspace entry.

### Changelogs

Each crate gets a `CHANGELOG.md` entry:

```markdown
## [0.2.0]

### ✨ Features

#### add TTL support for cache entries ([#123](https://github.com/owner/repo/pull/123)) by @alice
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
   git tag -d apollo-cache@0.2.0
   git push origin :refs/tags/apollo-cache@0.2.0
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
5. **Merge merge-back PRs promptly**: Keep main up to date
6. **Communicate breaking changes**: Use clear commit messages and changelog entries
