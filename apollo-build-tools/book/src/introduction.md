# Introduction

**Release Planner** is a Rust CLI tool for managing releases in the apollo-platform-rs workspace. It automates the complex task of releasing multiple interdependent crates while maintaining semantic versioning guarantees.

## Key Features

- **Conventional Commit Parsing**: Automatically determines version bumps from commit messages
- **Dependency-Aware Releases**: Cascades releases to dependent crates
- **Semver Validation**: Integrates with cargo-semver-checks to validate breaking changes
- **Breaking Change Enforcement**: Ensures breaking changes are marked with `!` in commits
- **Changelog Generation**: Auto-generates changelogs grouped by change type
- **Git Integration**: Creates commits, tags, and GitHub releases

## Why Release Planner?

Managing releases in a monorepo with ~24 crates presents unique challenges:

1. **Interdependencies**: When `apollo-cache` is updated, `apollo-cache-memory` and `apollo-cache-redis` may need updates too
2. **Version Consistency**: Dependent crates need their dependency versions updated
3. **Release Ordering**: Crates must be released in topological order (dependencies before dependents)
4. **Semver Compliance**: Breaking changes must be properly versioned and communicated

Release Planner solves these problems by:

- Building a dependency graph from workspace metadata
- Analyzing commits to determine appropriate version bumps
- Generating release plans that include all affected crates
- Validating that breaking changes are properly marked
- Executing releases in the correct order

## Not Published to crates.io

These crates are **not published to crates.io**. Instead, releases are managed through:

- Git tags (`{crate}-v{version}`)
- GitHub releases with changelogs
- Version bumps in Cargo.toml files

This means cargo-semver-checks compares against git tags rather than crates.io versions.

## Quick Example

```bash
# See what would be released
just release-plan apollo-cache

# Output:
# Release Plan
#
# 1. apollo-cache 0.1.0 → 0.2.0 (minor: 2 new feature(s)) ←
# 2. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)
# 3. apollo-cache-redis 0.1.0 → 0.1.1 (patch: dependency update)
#
# Total: 3 crate(s) to release
```

## Project Structure

```
tools/release-planner/
├── Cargo.toml
├── book/                    # This documentation
└── src/
    ├── main.rs              # CLI entry point
    ├── commits.rs           # Conventional commit parsing
    ├── graph.rs             # Dependency graph analysis
    ├── plan.rs              # Release plan generation
    ├── version.rs           # Semver calculations
    └── changelog.rs         # Changelog generation
```
