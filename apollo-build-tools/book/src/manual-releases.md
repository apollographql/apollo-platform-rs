# Manual Releases

Releases are triggered manually through GitHub Actions. This page covers the release process in detail.

## Triggering a Release

### Via GitHub UI

1. Go to the repository on GitHub
2. Click **Actions** tab
3. Select **Release** workflow from the left sidebar
4. Click **Run workflow** button
5. Fill in the inputs:
   - **Crate**: Name of the crate to release (e.g., `apollo-cache`)
   - **Dry run**: Check to preview without making changes
6. Click **Run workflow**

### Via GitHub CLI

```bash
# Production release
gh workflow run release.yml -f crate=apollo-cache

# Dry run
gh workflow run release.yml -f crate=apollo-cache -f dry_run=true

# Watch the workflow
gh run watch
```

## Release Stages

### Stage 1: Plan Generation

The workflow generates a release plan showing:
- Primary crate and its version bump
- Dependent crates that need updates
- Commits included in each release

```
Release Plan

1. apollo-cache 0.1.0 → 0.2.0 (minor: 2 new feature(s)) ←
   - feat(apollo-cache): add TTL support
   - feat(apollo-cache): add statistics API

2. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)

3. apollo-cache-redis 0.1.0 → 0.1.1 (patch: dependency update)

Total: 3 crate(s) to release
```

### Stage 2: Validation

For each crate in the plan:
1. Run cargo-semver-checks against last release tag
2. Verify breaking changes are marked with `!`
3. Fail if validation doesn't pass

### Stage 3: Execution

If validation passes and not a dry run:

1. **Update Cargo.toml files**
   - Bump version in each crate
   - Update dependency versions

2. **Generate changelogs**
   - Create/update CHANGELOG.md in each crate directory

3. **Create git commit**
   ```
   release: apollo-cache and 2 dependent(s)

   Released crates:
   - apollo-cache 0.1.0 → 0.2.0
   - apollo-cache-memory 0.1.0 → 0.1.1
   - apollo-cache-redis 0.1.0 → 0.1.1
   ```

4. **Create git tags**
   ```
   apollo-cache-v0.2.0
   apollo-cache-memory-v0.1.1
   apollo-cache-redis-v0.1.1
   ```

5. **Push to main**
   ```bash
   git push origin main --follow-tags
   ```

6. **Create GitHub releases**
   - One release per crate
   - Changelog as release notes

## Dry Run

A dry run shows what would happen without making changes:

```
DRY RUN - The following would be released:
  - apollo-cache 0.1.0 → 0.2.0 (Minor)
  - apollo-cache-memory 0.1.0 → 0.1.1 (Patch)
  - apollo-cache-redis 0.1.0 → 0.1.1 (Patch)

No changes were made.
```

Use dry run to:
- Verify the release plan looks correct
- Check that validation passes
- Preview version bumps

## Viewing Release Output

### GitHub Actions UI

1. Go to **Actions** tab
2. Click on the running/completed workflow
3. Expand job steps to see output

### GitHub CLI

```bash
# List recent runs
gh run list --workflow=release.yml

# View specific run
gh run view <run-id>

# View logs
gh run view <run-id> --log
```

## Created Artifacts

### Git Tags

Tags follow the format `{crate}-v{version}`:

```
apollo-cache-v0.2.0
apollo-cache-memory-v0.1.1
apollo-cache-redis-v0.1.1
```

View tags:
```bash
git tag -l "apollo-cache-*"
git tag -l "*-v0.2.0"
```

### GitHub Releases

Each crate gets a GitHub release:

- **Title**: `apollo-cache v0.2.0`
- **Tag**: `apollo-cache-v0.2.0`
- **Notes**: Generated changelog

View releases:
```bash
gh release list
gh release view apollo-cache-v0.2.0
```

### Changelog Files

Each crate's CHANGELOG.md is updated:

```markdown
# Changelog

## [0.2.0] - 2025-01-15

### Features
- Add TTL support (#123)
- Add statistics API (#124)

## [0.1.0] - 2025-01-01

### Features
- Initial release
```

## Failure Scenarios

### Validation Failure

If cargo-semver-checks detects unmarked breaking changes:

```
Error: cargo-semver-checks detected breaking changes in apollo-cache,
but no commits are marked with '!'.
```

**Resolution**: Go back and amend commits with `!` marker, then re-run.

### Nothing to Release

If no changes since last release:

```
Release Plan

No releases needed.
```

**Resolution**: This is informational. The workflow completes successfully.

### Push Failure

If pushing fails (e.g., branch protection):

```
Error: failed to push some refs
```

**Resolution**: Check branch protection rules, ensure workflow has write permissions.

## Local Release Testing

Test the release process locally (without pushing):

```bash
# Generate plan
just release-plan apollo-cache

# Execute locally (creates commits and tags)
just release apollo-cache

# Verify changes
git log --oneline -5
git tag -l "apollo-cache-*"

# Undo (if testing)
git reset --hard HEAD~1
git tag -d apollo-cache-v0.2.0
```

## Re-running Failed Releases

If a release fails partway through:

1. **Check what was done**
   - Were commits created? (`git log`)
   - Were tags created? (`git tag -l`)
   - Were GitHub releases created? (`gh release list`)

2. **Clean up partial state**
   ```bash
   # Delete local tag
   git tag -d apollo-cache-v0.2.0

   # Delete remote tag
   git push origin :refs/tags/apollo-cache-v0.2.0

   # Delete GitHub release
   gh release delete apollo-cache-v0.2.0

   # Reset commit (if pushed)
   git revert <commit-hash>
   ```

3. **Fix the issue**

4. **Re-run the release**

## Best Practices

1. **Always dry run first** for significant releases
2. **Review the plan** before confirming
3. **Release during low-traffic times** if possible
4. **Monitor the workflow** to catch failures early
5. **Communicate releases** to the team
6. **Keep releases small** - easier to troubleshoot
