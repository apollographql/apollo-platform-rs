# Configuration

This page covers configuration options for Release Planner and related tools.

## Release Planner Configuration

Release Planner currently uses convention over configuration. Most behavior is determined by:

- Workspace structure (from `cargo metadata`)
- Git history (commits and tags)
- Conventional commit format

### Tag Format

By default, tags follow the format:

```
{crate-name}@{version}
```

Examples:
- `apollo-cache@0.1.0`
- `apollo-errors-core@1.2.3`

Set [`tags.template`](#release-settings-build-toolsconfigtoml) to name them differently.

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

# Release commands pass their arguments through
release-plan *args:
    cargo run -p apollo-build-tools -- release plan {{args}}

release-start *args:
    cargo run -p apollo-build-tools -- release start {{args}}
```

## GitHub Actions Configuration

### Workflow Inputs

`release-prep.yml`, `release-rc.yml` and `release-ship.yml` each identify the release by
a `release` input holding its slug, and build `release/<slug>` from it:

```yaml
on:
  workflow_dispatch:
    inputs:
      release:
        description: 'Release slug (e.g. jolly-farmer for release/jolly-farmer)'
        required: true
        type: string
```

`release-prep.yml` also takes `releases` (the `crate@version` list) and `ref` (the ref
to branch from), and `release-rc.yml` takes `dry_run`.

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
   - `Validate PR`
   - `Test (linux)`
   - `Test (macos)`

3. **Require branches to be up to date**

4. **Allow force pushes** (for release workflow)
   - Or use a PAT with bypass permissions

## Release Settings (`.build-tools/config.toml`)

The release commands, `check licenses` and `check pr` read their settings from
`.build-tools/config.toml`, the file that also declares the repository rules under
`[policy]`. Unknown keys are errors that name the key's path.

```toml
version = 1

# How released crates are published: "crates-io" or "registry".
[strategy]
publish = "crates-io"

[crates_io]
# Added as an owner of newly published crates.
owner = "github:apollographql:runtime-readiness"
# The license published crates must carry...
license = "Elastic-2.0"
# ...except these, which publish under MIT.
mit_crates = ["apollo-errors", "apollo-errors-derive"]

# The account that opens dependency update PRs.
[actors.dependency-bot]
login = "svc-secops"
bypass = { user = "svc-secops" }
```

Every other release setting has a default that suits apollo-platform-rs, so its file
leaves them out. A repository with a different trunk and tag style might set:

```toml
[repository]
github = "acme/widgets"

[branches]
trunk = "dev"

[tags]
template = "v{version}-{crate}"

[prerelease]
identifier = "beta"
first = 0
```

| Key | Description |
|-----|-------------|
| `strategy.publish` | `crates-io` publishes with version-only dependency references; `registry` adds `registry = "<name>"` to them and needs `--registry-name`. `--publish-strategy` overrides it. Required unless `--publish-strategy` is given. |
| `crates_io.owner` | Owner added to newly published crates. Unset adds none. |
| `crates_io.license` | License every published crate must carry, checked by `release start`, `check licenses` and `release ci crates-publish`. Unset skips the check. |
| `crates_io.mit_crates` | Crates allowed to publish under MIT instead of `license`. |
| `repository.github` | The GitHub repository, as `owner/name`, that changelog and release links point to. Defaults to the `origin` remote's repository; commands that need it fail, naming this key, when `origin` isn't a GitHub URL. `--github-repo` (or `GITHUB_REPOSITORY`) overrides it. |
| `branches.trunk` | The branch releases start from (`release start --git-ref` overrides it), whose new commits a release's picks are compared against, and that merge-back PRs target. Defaults to `main`. Rulesets in `[policy]` must name it as `~DEFAULT_BRANCH`. |
| `branches.long_lived_prefix` | The prefix of long-lived release lines: branches kept to maintain an older version. Defaults to `lts/`. It must end in `/` and can't overlap `release/` or `reconcile/`, so the release commands never delete such a branch. |
| `tags.template` | How release tags are named, with `{crate}` and `{version}` each appearing once. Defaults to `{crate}@{version}`. RC tags use the same template with the RC version. |
| `prerelease.identifier` | The SemVer prerelease identifier of the RCs the tool cuts, as in `1.2.0-rc.1`. ASCII letters, digits and hyphens, not only digits. Defaults to `rc`. A tag with any prerelease version never counts as a crate's last release, whatever its identifier. |
| `prerelease.first` | The number of a release's first RC. Defaults to `1`. |
| `actors.dependency-bot.login` | GitHub login whose PRs skip the changeset check when they change only `Cargo.toml`, `Cargo.lock` or workflow files and their title isn't marked breaking. When unset, every PR follows the normal changeset rules. The same actor can be named in the repository rules' bypass lists. |

These settings used to live in `.release.toml` at the repository root. Every command
that reads `config.toml` now fails while that file exists, and says where each setting
goes: `[strategy]` and `[crates_io]` move unchanged, and `[pr_checks] dependency_bot`
becomes `[actors.dependency-bot] login`.
