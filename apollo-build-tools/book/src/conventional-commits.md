# Conventional Commits

Release Planner uses the [Conventional Commits](https://www.conventionalcommits.org/) specification to automatically determine version bumps. This page explains the format and how it maps to semantic versioning.

## Commit Format

```
<type>[optional scope][!]: <description>

[optional body]

[optional footer(s)]
```

### Components

| Component | Required | Description |
|-----------|----------|-------------|
| `type` | Yes | The type of change (feat, fix, etc.) |
| `scope` | No | The crate or area affected |
| `!` | No | Indicates a breaking change |
| `description` | Yes | Short summary of the change |
| `body` | No | Detailed explanation |
| `footer` | No | Additional metadata |

## Commit Types

### Types That Trigger Releases

| Type | Version Bump | Description |
|------|--------------|-------------|
| `feat` | Minor | A new feature |
| `fix` | Patch | A bug fix |
| `perf` | Patch | Performance improvement |

### Types That Don't Trigger Releases

These types are valid but don't cause version bumps on their own:

| Type | Description |
|------|-------------|
| `docs` | Documentation only |
| `style` | Code style (formatting, whitespace) |
| `refactor` | Code change that neither fixes a bug nor adds a feature |
| `test` | Adding or modifying tests |
| `build` | Build system or dependencies |
| `ci` | CI configuration |
| `chore` | Other changes that don't modify src |

## Breaking Changes

Breaking changes **must** be indicated by adding `!` after the type (and scope if present):

```
feat!: remove deprecated API

fix(apollo-cache)!: change cache key format
```

Alternatively, include `BREAKING CHANGE:` in the footer:

```
feat: redesign cache interface

BREAKING CHANGE: Cache trait now requires async methods
```

### Breaking Change Enforcement

Release Planner integrates with cargo-semver-checks to **enforce** breaking change markers:

1. On PR, cargo-semver-checks analyzes the code for API breaking changes
2. If breaking changes are detected, the tool checks for `!` in commit messages
3. If `!` is missing, the PR validation **fails**

This ensures developers explicitly acknowledge breaking changes.

## Scopes

Scopes help identify which crate a commit affects:

```
feat(apollo-cache): add TTL support
fix(apollo-compression): handle empty input
```

When determining which commits affect a crate, Release Planner:

1. Checks if the scope matches the crate name
2. If no scope, assumes the commit may affect any crate

**Best practice**: Always include a scope for clarity.

## Version Bump Rules

Release Planner determines the version bump using the highest-priority change:

| Condition | Bump |
|-----------|------|
| Any commit has `!` or `BREAKING CHANGE` | Major |
| Any `feat` commit (without breaking) | Minor |
| Only `fix`, `perf`, etc. | Patch |
| No relevant commits | None |

### Examples

```bash
# These commits result in a MINOR bump (0.1.0 → 0.2.0)
feat: add new caching strategy
fix: correct memory leak

# These commits result in a MAJOR bump (0.1.0 → 1.0.0)
feat!: remove deprecated methods
fix: update error handling

# These commits result in a PATCH bump (0.1.0 → 0.1.1)
fix: handle edge case in parser
perf: optimize hot path
```

## Good Commit Examples

```bash
# Feature with scope
feat(apollo-cache): add LRU eviction policy

# Bug fix with PR reference
fix(apollo-compression): handle zero-length input (#123)

# Breaking change
feat(apollo-json)!: change parse return type to Result

# Detailed commit with body
feat(apollo-cache): add distributed cache support

Implements a new distributed caching backend that supports
Redis cluster mode. This allows horizontal scaling of the
cache layer across multiple nodes.

Closes #456
```

## Bad Commit Examples

```bash
# ❌ Missing type
added new feature

# ❌ Type not lowercase
FEAT: add feature

# ❌ Missing colon
feat add new feature

# ❌ Breaking change not marked (will fail CI if detected)
feat: remove public method  # Should be feat!:

# ❌ Vague description
fix: stuff
```

## Validating Commits

Before pushing, validate your commits:

```bash
just lint-commits
```

This checks all commits since `origin/main` for proper format.

## Integration with CI

The PR workflow automatically:

1. Validates all commit messages follow conventional format
2. Runs cargo-semver-checks on modified crates
3. Fails if breaking changes exist but aren't marked with `!`

See [PR Validation](./pr-validation.md) for details.
