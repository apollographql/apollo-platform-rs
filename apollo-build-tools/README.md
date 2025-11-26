# Apollo Build Tools

A Rust CLI tool for managing builds, releases, and PRs in the apollo-platform-rs workspace.

## Features

- **Conventional Commit Parsing** - Automatically determines version bumps from commit messages
- **Dependency-Aware Releases** - Cascades releases to dependent crates
- **Semver Validation** - Integrates with cargo-semver-checks to validate breaking changes
- **Breaking Change Enforcement** - Ensures breaking changes are marked with `!` in commits
- **Changelog Generation** - Auto-generates changelogs grouped by change type
- **File-Based Changelog Rollup** - Collects changelog entries from individual files
- **PR Management** - Create and validate PRs with conventional commit titles
- **Git Integration** - Creates commits, tags, and GitHub releases

## Quick Start

```bash
# Create a PR with AI-generated title
just pr

# Validate PR (for CI)
just pr-validate

# See what would be released
just release-plan apollo-cache

# Execute release
just release apollo-cache
```

## Commands

### PR Management

| Command | Description |
|---------|-------------|
| `just pr` | Create PR with AI-generated conventional commit title |
| `just pr-draft` | Create draft PR with AI-generated title |
| `just pr-validate` | Validate PR title and body format (for CI) |

#### PR Body Format

All PRs must include these sections:

```markdown
## Change

Describe what this PR changes. What problem does it solve?

## Impact

Who is affected? What are the risks? Breaking changes?

## Review Strategy

How should reviewers approach this? What needs attention?
```

#### CI Validation

Add to your CI workflow:

```yaml
- name: Validate PR
  run: just pr-validate
```

This validates:
1. **Title format** - Must be a valid conventional commit
2. **Breaking flag** - `!` must match cargo-semver-checks results
3. **Body format** - Must contain Change, Impact, and Review Strategy sections

### Release Management

| Command | Description |
|---------|-------------|
| `just release-plan <crate>` | Generate release plan (dry-run) |
| `just release <crate>` | Execute release |
| `just release-dry-run <crate>` | Execute release dry-run |
| `just lint-commits` | Validate conventional commits |
| `just semver-check <crate>` | Run semver checks |
| `just check-breaking <crate>` | Check if breaking changes are marked |

### Release Branch Workflow

For coordinated releases with release candidates:

| Command | Description |
|---------|-------------|
| `just release-branch-create <name> <crates...>` | Create release branch with RC and release PRs |
| `just release-branch-status [name]` | Show status of release branches |
| `just release-branch-publish-rc <name>` | Publish current RC, create next RC PR |
| `just release-branch-finalize <name>` | Tag, cleanup, and merge to main |

See [Release Branch Workflow](#release-branch-workflow-1) for detailed usage.

### Changelog Management

| Command | Description |
|---------|-------------|
| `just changelog <crate>` | Generate changelog from commits |
| `just changelog-list <crate>` | List pending changelog entries |
| `just changelog-preview <crate>` | Preview changelog rollup |
| `just changelog-rollup <crate> <version>` | Roll up changelog files |
| `just changelog-generate <crate>` | Generate changelog entry using AI |

### Workspace Utilities

| Command | Description |
|---------|-------------|
| `just list-crates` | List all workspace crates |
| `just dep-graph` | Show dependency graph |
| `just deps <crate>` | Show dependencies of a crate |
| `just dependents <crate>` | Show crates that depend on a crate |

## File-Based Changelog Rollup

Instead of deriving changelogs from commit messages, use a file-based approach where each change gets its own markdown file in a `changesets/` directory.

### Directory Structure

```
my-crate/
├── changesets/
│   ├── fix-memory-leak.md
│   ├── add-caching.md
│   └── breaking-api-change.md
├── CHANGELOG.md
└── ...
```

### Changeset Entry Format

Each file in `changesets/` should be a markdown file with a conventional commit prefix:

```markdown
fix: resolve memory leak in connection pool

The connection pool was not properly releasing connections when errors occurred.
This fix ensures connections are always returned to the pool.
```

Supported prefixes:
- `feat:` / `feat!:` - New features (breaking if `!`)
- `fix:` - Bug fixes
- `perf:` - Performance improvements
- `docs:` - Documentation changes
- Other prefixes default to "Other Changes"

### How It Works

1. **Add changeset file**: When making a change, add a markdown file to `changesets/`
2. **Commit normally**: The changelog file gets committed with your changes
3. **At release time**: Run `just changelog-rollup <crate> <version>`
4. **PR metadata extracted**: The tool automatically extracts PR number and authors from git history
5. **Cherry-picks followed**: If a commit is cherry-picked, the tool traces back to the original PR
6. **CHANGELOG.md updated**: Entries are grouped by type and formatted beautifully
7. **Files deleted**: Original changelog files are removed after rollup

### Example Output

```markdown
## [1.2.0] - 2024-01-15

### 💥 Breaking Changes

- **Remove deprecated API** ([#123](https://github.com/org/repo/pull/123)) - @alice, @bob

### ✨ Features

- **Add connection pooling** ([#125](https://github.com/org/repo/pull/125)) - @charlie

### 🐛 Bug Fixes

- **Fix memory leak in cache** ([#124](https://github.com/org/repo/pull/124)) - @alice
```

### AI-Assisted Changelog Generation

The `changelog-generate` command uses Claude or Codex to analyze your changes and generate a well-formatted changelog entry:

```bash
# Generate a changelog entry using AI
just changelog-generate apollo-errors-rs

# Generate with a custom filename
just changelog-generate apollo-errors-rs my-feature

# Generate comparing against a different base
just changelog-generate apollo-errors-rs "" origin/release-1.0
```

1. **Analyzes all changes**: Compares your current branch against a base ref
2. **Runs semver-checks**: Determines if changes are breaking
3. **Includes commit context**: Provides commit messages to the AI
4. **Generates proper format**: Creates a file with conventional commit prefix
5. **Auto-stages the file**: Adds the changelog to git staging

## Release Branch Workflow

The release branch workflow provides a structured way to release crates with release candidates (RCs) for testing before final release.

### Overview

```
main ─────────────────────────────────────────────────────────────────►
       │                                                        ▲
       │ create release branch                                  │ merge tag
       ▼                                                        │
release/name ──────────────────────────────────────────────────────►
       │                    │                            ▲
       │ RC PR              │ release PR                 │ (merged)
       ▼                    ▼                            │
release/name-rc ──────►    release/name-final ───────────┘
       (rc.1, rc.2...)          (final versions)
```

### Workflow Steps

#### 1. Create Release Branch

```bash
just release-branch-create apollo-errors apollo-errors-core apollo-errors-derive apollo-errors
```

This command:
- Creates `release/apollo-errors` branch from current HEAD
- Creates `release/apollo-errors-rc` branch with RC versions (e.g., `0.1.0-rc.1`)
- Creates `release/apollo-errors-final` branch with final versions
- Opens an RC PR (merges into release branch)
- Opens a draft Release PR (merges into release branch)
- Stores metadata in `.release/apollo-errors.json`

#### 2. Test Release Candidate

1. Review and merge the RC PR
2. Run `just release-branch-publish-rc apollo-errors` to:
   - Create and push RC tags (e.g., `apollo-errors-v0.1.0-rc.1`)
   - Create new RC PR with incremented version (e.g., `rc.2`)

Repeat step 2 as needed until the release is ready.

#### 3. Finalize Release

1. Mark the Release PR as ready for review
2. Merge the Release PR
3. Run `just release-branch-finalize apollo-errors` to:
   - Create and push final version tags
   - Close any open RC PRs
   - Delete release branches
   - Create a PR to merge the tag into main

### Status and Monitoring

```bash
# Show status of all release branches
just release-branch-status

# Show status of a specific release
just release-branch-status apollo-errors
```

### Branch Structure

| Branch | Purpose |
|--------|---------|
| `release/<name>` | Base release branch, target for RC and final PRs |
| `release/<name>-rc` | RC version changes, merged to release branch |
| `release/<name>-final` | Final version changes, merged to release branch |
| `merge-<name>` | Created to merge tag into main after finalization |

### Metadata Storage

Release metadata is stored in `.release/<name>.json`:

```json
{
  "name": "apollo-errors",
  "crates": ["apollo-errors-core", "apollo-errors-derive", "apollo-errors"],
  "rc_number": 1,
  "created_at": "2024-01-15T10:30:00Z",
  "rc_pr_number": 123,
  "release_pr_number": 124
}
```
