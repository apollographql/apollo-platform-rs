# Introduction

**apollo-build-tools** is a Rust CLI tool for managing releases in the apollo-platform-rs workspace. It automates the complex task of releasing multiple interdependent crates while maintaining semantic versioning guarantees and build reproducibility.

## Key Features

- **Pinned Dependency Model**: Crates use tagged versions by default, ensuring reproducible builds
- **Explicit Release Coordination**: Only release crates together when explicitly required
- **Conventional Commit Parsing**: Automatically determines version bumps from commit messages
- **Semver Validation**: Integrates with cargo-semver-checks to validate breaking changes
- **Release Branches**: Support for release candidates (RCs) for significant releases
- **Changelog Generation**: Auto-generates changelogs grouped by change type
- **Git Integration**: Creates commits, tags, and GitHub releases

## The Dependency Model

This workspace uses a **pinned dependency model** where internal crate dependencies exist in one of two states:

### Pinned (Default)
```toml
apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.1.0" }
```
- Uses exact code from the tagged release
- Builds are reproducible across machines and time
- Crate can be released independently

### Unpinned
```toml
apollo-errors-core = { path = "../apollo-errors-core" }
```
- Uses current local code
- Signals "I need unreleased changes"
- Crate **must** release together with its dependency

This model solves the "cascading release" problem common in monorepos: a small fix in a core crate doesn't force releases of all dependent crates.

## Why apollo-build-tools?

Managing releases in a monorepo with many crates presents unique challenges:

1. **Build Reproducibility**: When you build `apollo-errors` v0.1.0 today or next year, it should use the exact same dependency versions
2. **Release Coordination**: Some changes require multiple crates to release together
3. **Minimal Releases**: Don't bump dependencies unless absolutely necessary
4. **Release Ordering**: Crates must be released in topological order (dependencies before dependents)
5. **Semver Compliance**: Breaking changes must be properly versioned and communicated

apollo-build-tools solves these problems by:

- Parsing Cargo.toml to detect pinned vs unpinned dependencies
- Building a dependency graph from workspace metadata
- Analyzing commits to determine appropriate version bumps
- Generating release plans that include only the crates that need releasing
- Validating that breaking changes are properly marked
- Executing releases in the correct order
- Re-pinning dependencies after release

## Not Published to crates.io

These crates are **not published to crates.io**. Instead, releases are managed through:

- Git tags (`{crate}-v{version}`)
- GitHub releases with changelogs
- Version bumps in Cargo.toml files

Consumers depend on crates via git tags:
```toml
apollo-errors = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-v0.1.0" }
```

## Quick Example

```bash
# See what would be released
just release-plan apollo-cache

# Output:
# Release Plan
#
# 1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)
#
# Total: 1 crate to release
```

If another crate has an **unpinned** dependency on `apollo-cache`, it would also be included:

```bash
# Output when apollo-cache-memory has path dep to apollo-cache:
# Release Plan
#
# 1. apollo-cache 0.1.0 → 0.2.0 (minor: new feature)
# 2. apollo-cache-memory 0.1.0 → 0.2.0 (minor: uses new cache API)
#
# Total: 2 crates to release
```

## Project Structure

```
apollo-build-tools/
├── Cargo.toml
├── book/                    # This documentation
└── src/
    ├── main.rs              # CLI entry point
    ├── commits.rs           # Conventional commit parsing
    ├── graph.rs             # Dependency graph analysis
    ├── plan.rs              # Release plan generation
    ├── version.rs           # Semver calculations
    ├── changelog.rs         # Changelog generation
    └── cmd/
        └── release/
            ├── mod.rs       # Release commands
            └── branch.rs    # Release branch workflow
```

## Next Steps

- [Getting Started](./getting-started.md) - Install and configure the tool
- [Developer Workflow](./developer-workflow.md) - Day-to-day development process
- [Dependency Pinning](./dependency-pinning.md) - Understanding the pinning model
- [Release Process](./release-process.md) - How to release crates
