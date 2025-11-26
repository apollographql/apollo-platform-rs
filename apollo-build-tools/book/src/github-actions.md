# GitHub Actions

Release Planner is integrated with GitHub Actions for automated PR validation and releases.

## Workflows Overview

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `pr.yml` | Pull Request | Validate commits, check breaking changes, build & test |
| `release.yml` | Manual dispatch | Execute releases, create tags and GitHub releases |

## Workflow Files

Workflows are located in `.github/workflows/`:

```
.github/
└── workflows/
    ├── pr.yml        # PR validation
    └── release.yml   # Release execution
```

## PR Workflow (`pr.yml`)

Runs on every pull request to `main`.

### Jobs

```yaml
jobs:
  lint-commits:     # Validate conventional commit format
  check-breaking:   # Run cargo-semver-checks
  build:            # Build, test, clippy, fmt
  doc:              # Build documentation
```

### lint-commits

Validates all commit messages follow conventional commit format:

```yaml
- name: Validate commit messages
  run: |
    ./target/release/release-planner validate-commits --base origin/main
```

### check-breaking

Detects breaking changes and ensures they're marked with `!`:

```yaml
- name: Get changed crates
  id: changed
  run: |
    # Extract crate names from changed file paths
    CHANGED_FILES=$(git diff --name-only origin/main...HEAD)
    # ... parse to get crate names ...

- name: Check breaking changes for modified crates
  run: |
    for crate in ${{ steps.changed.outputs.crates }}; do
      ./target/release/release-planner check-breaking "$crate"
    done
```

### build

Standard Rust CI checks:

```yaml
- name: Check formatting
  run: cargo fmt --all -- --check

- name: Clippy
  run: cargo clippy --all-targets --all-features -- -D warnings

- name: Build
  run: cargo build --all-targets

- name: Test
  run: cargo test --all-targets
```

### doc

Ensures documentation builds without warnings:

```yaml
- name: Build docs
  run: cargo doc --no-deps --all-features
  env:
    RUSTDOCFLAGS: -D warnings
```

## Release Workflow (`release.yml`)

Manually triggered to execute releases.

### Inputs

| Input | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `crate` | string | Yes | - | Crate to release |
| `dry_run` | boolean | No | false | Preview without changes |

### Jobs

```yaml
jobs:
  plan:       # Generate release plan
  validate:   # Validate breaking changes
  release:    # Execute release (if not dry run)
  dry-run:    # Show what would happen (if dry run)
```

### plan

Generates the release plan:

```yaml
- name: Generate release plan
  id: plan
  run: |
    PLAN=$(./target/release/release-planner plan "${{ inputs.crate }}" --format json)
    echo "plan<<EOF" >> $GITHUB_OUTPUT
    echo "$PLAN" >> $GITHUB_OUTPUT
    echo "EOF" >> $GITHUB_OUTPUT
```

### validate

Runs cargo-semver-checks on all crates in the plan:

```yaml
- name: Validate breaking changes
  run: |
    CRATES=$(echo '${{ needs.plan.outputs.plan }}' | jq -r '.items[].name')
    for crate in $CRATES; do
      ./target/release/release-planner check-breaking "$crate"
    done
```

### release

Executes the release:

```yaml
- name: Execute release
  run: |
    ./target/release/release-planner release "${{ inputs.crate }}"

- name: Push changes and tags
  run: |
    git push origin main --follow-tags

- name: Create GitHub releases
  run: |
    # For each crate in plan, create a GitHub release
    CRATES=$(echo '${{ needs.plan.outputs.plan }}' | jq -r '.items[] | "\(.name) \(.new_version)"')
    while IFS= read -r line; do
      CRATE_NAME=$(echo "$line" | cut -d' ' -f1)
      VERSION=$(echo "$line" | cut -d' ' -f2)
      TAG="${CRATE_NAME}-v${VERSION}"
      CHANGELOG=$(./target/release/release-planner changelog "$CRATE_NAME" --version "$VERSION")

      gh release create "$TAG" \
        --title "$CRATE_NAME v$VERSION" \
        --notes "$CHANGELOG"
    done <<< "$CRATES"
```

## Triggering Releases

### Via GitHub UI

1. Navigate to **Actions** tab
2. Select **Release** workflow
3. Click **Run workflow**
4. Enter crate name
5. Optionally check dry run
6. Click **Run workflow**

### Via GitHub CLI

```bash
# Trigger release
gh workflow run release.yml -f crate=apollo-cache

# Trigger dry run
gh workflow run release.yml -f crate=apollo-cache -f dry_run=true
```

## Permissions

The release workflow needs these permissions:

```yaml
permissions:
  contents: write  # Push commits and tags
```

The `GITHUB_TOKEN` is used for:
- Pushing commits to main
- Creating tags
- Creating GitHub releases via `gh`

## Caching

Both workflows use caching to speed up builds:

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

## Workflow Diagram

```mermaid
flowchart TD
    subgraph PR["Pull Request"]
        direction TB
        PRT[Pull Request Opened]
    end

    subgraph PRWF["pr.yml"]
        direction TB
        LC[lint-commits]
        CB[check-breaking]
        B[build]
        D[doc]
        LC & CB --> B & D
    end

    AllPass{All pass?}
    Merge[Merge to main]
    Manual[Manual Trigger]

    subgraph RWF["release.yml"]
        direction TB
        Plan[plan]
        Validate[validate]
        Release[release]
        DryRun[dry-run]
        Push[Push commits, tags<br/>Create GitHub releases]

        Plan --> Validate
        Validate --> Release & DryRun
        Release --> Push
    end

    PR --> PRWF
    PRWF --> AllPass
    AllPass -->|Yes| Merge
    Merge -.-> Manual
    Manual --> RWF
```

## Customizing Workflows

### Adding Jobs

Add new jobs to the workflow files:

```yaml
jobs:
  existing-job:
    # ...

  new-job:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      # ...
```

### Changing Trigger Conditions

```yaml
# Only run on certain paths
on:
  pull_request:
    branches: [main]
    paths:
      - '**.rs'
      - 'Cargo.toml'
      - 'Cargo.lock'
```

### Required Status Checks

Configure branch protection to require these checks:
- `lint-commits`
- `check-breaking`
- `build`
- `doc`
