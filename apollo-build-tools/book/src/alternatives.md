# Comparison with Alternatives

This page compares apollo-build-tools with two popular Rust release automation tools: [Knope](https://knope.tech/) and [release-plz](https://release-plz.ieni.dev/).

## Quick Comparison

| Feature | apollo-build-tools | Knope | release-plz |
|---------|-------------------|-------|-------------|
| Conventional commits | Yes | Yes | Yes |
| Changeset files | Yes | Yes | No (commits only) |
| Semver validation | Yes (cargo-semver-checks) | No | Yes (cargo-semver-checks) |
| Monorepo support | Yes | Yes | Yes |
| Release candidates | Yes | No | No |
| Pinned dependencies | Yes | No | No |
| Release branches | Yes (3-branch workflow) | Yes (single branch) | No (direct to main) |
| PR-based releases | Yes | Yes | Yes |
| GitHub releases | Yes | Yes | Yes |
| crates.io publishing | Manual | Yes | Yes |
| AI-assisted changesets | Yes | No | No |

## Why We Built Our Own

We evaluated both Knope and release-plz before building apollo-build-tools. While both are excellent tools, they didn't fit our specific requirements:

### 1. Pinned Dependency Model

Our workspace uses a **pinned dependency model** where internal crates reference each other via git tags rather than path dependencies:

```toml
# Pinned (stable reference)
apollo-cache = { git = "https://github.com/org/repo", tag = "apollo-cache-v1.0.0" }

# Unpinned (must release together)
apollo-cache = { path = "../apollo-cache" }
```

**Neither Knope nor release-plz support this model.** They assume all workspace crates use path dependencies and release together. Our model allows:

- Independent releases of unrelated crates
- Explicit coordination when crates need unreleased changes
- Downstream crates to stay on stable versions

### 2. Release Candidate Workflow

We require RC testing before final releases:

```
release/crate-v1.0.0      (main release branch)
release/crate-v1.0.0-rc   (RC for testing)
release/crate-v1.0.0-final (final with changelog)
```

**Neither tool supports RC releases.** Both go directly from PR merge to final release. Our workflow allows:

- Publishing RC tags for external testing
- Iterating on fixes before final release
- Curating changelogs on the final branch

### 3. Smart Changelog Merging

When updating the final branch, we preserve manual edits to changelogs:

```
1. CI generates changelog from changesets
2. Developer edits changelog on final branch
3. More commits pushed to release branch
4. CI updates final branch, preserving edits
```

Both alternatives regenerate changelogs from scratch, losing manual curation.

### 4. Breaking Change Enforcement

We enforce that breaking changes detected by cargo-semver-checks are marked with `!` in both:
- PR title
- Changeset file

This prevents accidental breaking changes from slipping through without proper versioning.

## Detailed Comparison

### Knope

[Knope](https://knope.tech/) is a flexible release automation tool with a bot-based workflow.

**How it works:**
1. PRs must include change files or conventional commits
2. Knope Bot maintains a "release preview" PR
3. Merging the release PR triggers version bumps and GitHub releases

**Strengths:**
- Flexible configuration
- Works with any language (not Rust-specific)
- Bot keeps release PR always up-to-date
- Good documentation

**Limitations for our use case:**
- No pinned dependency support
- No release candidate workflow
- No semver validation
- Single release branch (no RC/final separation)

**Best for:** Projects wanting a simple, automated release flow with change files.

### release-plz

[release-plz](https://release-plz.ieni.dev/) is a Rust-specific tool that automates releases from conventional commits.

**How it works:**
1. Every commit, CI generates a release PR
2. PR shows version bumps and changelog preview
3. Merging triggers tag creation and crates.io publish

**Strengths:**
- Zero configuration to start
- Integrates cargo-semver-checks
- Uses git-cliff for changelogs
- Publishes directly to crates.io

**Limitations for our use case:**
- No changeset files (commits only)
- No pinned dependency support
- No release candidate workflow
- Releases immediately on merge (no staging)
- Changelogs regenerated, not preserved

**Best for:** Projects wanting fully automated releases with minimal configuration.

### apollo-build-tools

**How it works:**
1. Developers create changeset files (AI-assisted)
2. `release start` creates release branch
3. CI creates final branch with changelog rollup
4. Optional: `release rc` for testing
5. Merge final PR, then `release finish`
6. CI creates tags and GitHub releases

**Strengths:**
- Pinned dependency model for controlled releases
- RC workflow for testing before release
- Smart changelog merging preserves edits
- Breaking change enforcement
- AI-assisted changeset generation

**Limitations:**
- More complex workflow
- Apollo-specific (not general purpose)
- Manual crates.io publishing
- Requires more CI configuration

**Best for:** Monorepos needing controlled, coordinated releases with RC testing.

## Migration Considerations

### From Knope

If migrating from Knope:
- Change files map directly to our changeset format
- You'll gain RC support and semver validation
- You'll need to adopt the pinned dependency model (or keep path deps)

### From release-plz

If migrating from release-plz:
- You'll need to create changeset files (our AI tool helps)
- Conventional commits still work for version calculation
- You'll gain RC support and changelog curation

## When to Use Each Tool

| Use Case | Recommended Tool |
|----------|------------------|
| Simple project, minimal config | release-plz |
| Multi-language monorepo | Knope |
| Need RC testing | apollo-build-tools |
| Pinned internal dependencies | apollo-build-tools |
| Want crates.io auto-publish | release-plz |
| Need changelog curation | apollo-build-tools |
| Prefer commits over files | release-plz |
| Prefer files over commits | Knope or apollo-build-tools |
