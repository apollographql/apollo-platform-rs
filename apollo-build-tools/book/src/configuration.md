# Configuration

This page covers configuration options for Release Planner and related tools.

## Release Planner Configuration

Release Planner currently uses convention over configuration. Most behavior is determined by:

- Workspace structure (from `cargo metadata`)
- Git history (commits and tags)
- Conventional commit format

### Tag Format

Tags must follow the format:

```
{crate-name}@{version}
```

This is not configurable. Examples:
- `apollo-cache@0.1.0`
- `apollo-errors-core@1.2.3`

### Commit Scopes

Scopes should match crate names for accurate filtering:

```bash
# Matches apollo-cache crate
feat(apollo-cache): add feature

# Matches apollo-cache-memory crate
fix(apollo-cache-memory): fix bug
```

## Workspace Configuration

### Root Cargo.toml

The workspace is configured in the root `Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = [
    "apollo-authentication-rs/crates/*",
    "apollo-cache-rs/crates/*",
    "apollo-clients-rs/crates/*",
    # ...
    "tools/*",  # Includes release-planner
]

[workspace.package]
edition = "2021"
license = "MIT OR Apache-2.0"

[workspace.dependencies]
# Shared dependencies...
```

### Crate Cargo.toml

Each crate inherits workspace settings:

```toml
[package]
name = "apollo-cache"
version = "0.1.0"
edition.workspace = true
license.workspace = true

[dependencies]
serde = { workspace = true }
```

## Tool Configuration

### mise.toml

Tool versions and tasks are configured in `mise.toml`:

```toml
[tools]
rust = "1.91.1"
just = "latest"
"cargo:cargo-semver-checks" = "0.45.0"
"cargo:cargo-watch" = "latest"

[env]
CARGO_TERM_COLOR = "always"
RUST_BACKTRACE = "1"

[tasks.build]
description = "Build all crates"
run = "cargo build --all-targets"

[tasks.test]
description = "Run all tests"
run = "cargo test --all-targets"
```

Install tools:
```bash
mise install
```

### Justfile

Task runner commands in `justfile`:

```just
# Default recipe
default:
    @just --list

# Build all crates
build:
    cargo build --all-targets

# Release commands
release-plan crate:
    cargo run -p release-planner -- plan {{crate}}

release crate:
    cargo run -p release-planner -- release {{crate}}
```

## GitHub Actions Configuration

### Workflow Inputs

The release workflow accepts inputs:

```yaml
on:
  workflow_dispatch:
    inputs:
      crate:
        description: 'Crate to release'
        required: true
        type: string
      dry_run:
        description: 'Perform a dry run'
        required: false
        type: boolean
        default: false
```

### Caching

Cargo caching is configured:

```yaml
- name: Cache cargo
  uses: actions/cache@v4
  with:
    path: |
      ~/.cargo/bin/
      ~/.cargo/registry/index/
      ~/.cargo/registry/cache/
      ~/.cargo/git/db/
      target/
    key: ${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock') }}
```

### Permissions

Release workflow needs write permissions:

```yaml
permissions:
  contents: write
```

## cargo-semver-checks Configuration

cargo-semver-checks can be configured per-crate:

```toml
# In crate's Cargo.toml
[package.metadata.cargo-semver-checks]
# Example: specify additional lints
```

However, we primarily configure via CLI flags:

```bash
cargo semver-checks --package apollo-cache --baseline-rev apollo-cache@0.1.0
```

## Environment Variables

### CI Environment

Set in GitHub Actions:

```yaml
env:
  CARGO_TERM_COLOR: always
  RUST_BACKTRACE: 1
```

### Local Development

Set in mise.toml or shell:

```bash
export CARGO_TERM_COLOR=always
export RUST_BACKTRACE=1
```

## Branch Protection

Recommended GitHub branch protection for `main`:

1. **Require pull request reviews**
   - At least 1 approval

2. **Require status checks**
   - `lint-commits`
   - `check-breaking`
   - `build`
   - `doc`

3. **Require branches to be up to date**

4. **Allow force pushes** (for release workflow)
   - Or use a PAT with bypass permissions

## Publish Strategy Configuration

Configure how released crates are published via CLI flags:

### Git Strategy (Default)

Publishes via git tags. Dependencies use `git + tag` references:

```bash
apollo-build-tools release update --publish-strategy git --repo-url https://github.com/org/repo
```

Resulting `Cargo.toml` dependency:
```toml
[dependencies]
apollo-errors = { git = "https://github.com/org/repo", tag = "apollo-errors@1.0.0", version = "1.0.0" }
```

### Crates.io Strategy

Publishes to crates.io. Dependencies use version-only references:

```bash
apollo-build-tools release update --publish-strategy crates-io
```

Resulting `Cargo.toml` dependency:
```toml
[dependencies]
apollo-errors = { version = "1.0.0" }
```

### Private Registry Strategy

Publishes to a private Cargo registry:

```bash
apollo-build-tools release update --publish-strategy registry --registry-name apollo-internal
```

Resulting `Cargo.toml` dependency:
```toml
[dependencies]
apollo-errors = { version = "1.0.0", registry = "apollo-internal" }
```

## PR Checks Configuration

The `[pr_checks]` section of `.release.toml` configures `check pr`:

```toml
[pr_checks]
# GitHub login of the account that opens automated dependency update PRs
dependency_bot = "svc-secops"
```

| Key | Description |
|-----|-------------|
| `dependency_bot` | GitHub login whose PRs skip the changeset check when they change only `Cargo.toml`, `Cargo.lock` or workflow files and their title isn't marked breaking. When unset, every PR follows the normal changeset rules. |

## Future Configuration Options

Potential future configuration via `.release.toml`:

```toml
# hypothetical .release.toml
[release]
tag_format = "{crate}-v{version}"
changelog_format = "keep-a-changelog"

[validation]
require_scope = true
require_pr_number = false

[changelog]
include_types = ["feat", "fix", "perf"]
exclude_types = ["docs", "style", "test"]
```

This is not currently implemented but could be added based on needs.
