# Getting Started

## Prerequisites

Ensure you have the following tools installed:

- **Rust** (1.83+)
- **just** (task runner)
- **cargo-semver-checks** (for breaking change detection)

Using mise (recommended):

```bash
mise install
```

Or install manually:

```bash
cargo install cargo-semver-checks
cargo install just
```

## Building Release Planner

Release Planner is part of the workspace, so it builds alongside other crates:

```bash
cargo build -p release-planner
```

For a release build:

```bash
cargo build -p release-planner --release
```

## Basic Usage

### List All Crates

See all crates in the workspace:

```bash
just list-crates

# Or directly:
cargo run -p release-planner -- list
```

### View Dependency Graph

Understand how crates relate to each other:

```bash
# Full graph
just dep-graph

# Dependencies of a specific crate
just deps apollo-cache-memory

# Crates that depend on a specific crate
just dependents apollo-cache
```

### Generate a Release Plan

Before releasing, preview what would happen:

```bash
just release-plan apollo-cache
```

This shows:
- Which crates will be released
- Version changes for each crate
- The reason for each version bump
- Commits included in the release

### Validate Commits

Check that your commits follow conventional commit format:

```bash
just lint-commits
```

### Check for Breaking Changes

Verify breaking changes are properly marked:

```bash
just check-breaking apollo-cache
```

## Workflow Overview

A typical release workflow:

1. **Make changes** following conventional commit format
2. **Open a PR** - CI validates commits and checks for unmarked breaking changes
3. **Merge to main** - PR is merged after review
4. **Trigger release** - Run the release workflow from GitHub Actions
5. **Review plan** - The workflow shows what will be released
6. **Releases created** - Tags and GitHub releases are created automatically

## Next Steps

- Learn about [Conventional Commits](./conventional-commits.md) format
- Understand the [Release Process](./release-process.md) in detail
- See all available commands in the [CLI Reference](./cli-reference.md)
