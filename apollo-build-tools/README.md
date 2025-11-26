# Apollo Build Tools

A Rust CLI tool for managing builds, releases, and PRs in the apollo-platform-rs workspace.

## Features

- **Conventional Commit Parsing** - Automatically determines version bumps from commit messages
- **Dependency-Aware Releases** - Cascades releases to dependent crates
- **Semver Validation** - Integrates with cargo-semver-checks to validate breaking changes
- **Breaking Change Enforcement** - Ensures breaking changes are marked with `!` in commits
- **Changelog Generation** - Auto-generates changelogs grouped by change type
- **File-Based Changesets** - Collects changelog entries from individual files
- **PR Management** - Create and validate PRs with conventional commit titles
- **Git Integration** - Creates commits, tags, and GitHub releases

## Quick Start

```bash
# Create a PR with AI-generated title
just pr

# Validate PR (for CI)
just pr-check

# See what would be released
just release-plan apollo-cache

# Start a release
just release-start apollo-cache
```

## Documentation

Full documentation is available in the book:

```bash
just book apollo-build-tools
```

Or see the [book/src](./book/src/) directory.

## Commands Overview

| Command | Description |
|---------|-------------|
| `changeset` | Changeset management (new, list, preview) |
| `check` | Validation commands (commits, PR, release) |
| `info` | Workspace information (crates, deps, changelog) |
| `pr` | PR creation |
| `release` | Release management (plan, start, rc, abort) |

### Changeset Commands

| Just Command | Description |
|--------------|-------------|
| `just changeset-new <crate>` | Generate changeset using AI |
| `just changeset-list <crate>` | List pending changesets |
| `just changeset-preview <crate>` | Preview changelog rollup |

### Check Commands

| Just Command | Description |
|--------------|-------------|
| `just lint-commits` | Validate conventional commits |
| `just pr-check` | Validate PR title, body, changesets |

### Info Commands

| Just Command | Description |
|--------------|-------------|
| `just list-crates` | List all workspace crates |
| `just dep-graph` | Show dependency graph |
| `just deps <crate>` | Show crate dependencies |
| `just dependents <crate>` | Show crate dependents |

### PR Commands

| Just Command | Description |
|--------------|-------------|
| `just pr` | Create PR with AI-generated title |
| `just pr-draft` | Create draft PR |

### Release Commands

| Just Command | Description |
|--------------|-------------|
| `just release-plan <crate>` | Preview release plan |
| `just release-start <crate>` | Start a release |
| `just release-finish` | Finish a release (trigger publish) |

## Changeset Format

Each change gets a markdown file in `<crate>/changesets/`:

```yaml
---
type: feat
description: add TTL support for cache entries
---

Optional longer description with more details.
```

Valid types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`

Add `!` for breaking changes: `type: feat!`

## Release Workflow

1. **Start release**: `just release-start apollo-errors`
2. **CI creates**: Final branch + PR with changelog
3. **(Optional) RC**: `apollo-build-tools release rc` for testing
4. **Merge PR**: Then run Release Publish workflow
5. **Reconcile**: Merge reconciliation PR to main

See [Release Branches](./book/src/release-branches.md) for detailed documentation.
