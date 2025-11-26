# GitHub Actions

This page documents the GitHub Actions workflows used for CI/CD, with detailed explanations for maintainers.

## Workflows Overview

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `pr.yml` | Pull Request | Validate commits, check breaking changes, build & test |
| `release.yml` | Manual dispatch | Create release branches and PR |
| `release-branch-update.yml` | Push to release branch | Auto-update RC and final branches |
| `release-branch.yml` | Manual dispatch | Tag and publish releases (RC or final) |

## Workflow Files

```
.github/
└── workflows/
    ├── pr.yml                    # PR validation
    ├── release.yml               # Create release branches (manual)
    ├── release-branch-update.yml # Auto-update derivatives (push-triggered)
    └── release-branch.yml        # Tag and publish releases (manual)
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
    ./target/release/apollo-build-tools validate commits --base origin/main
```

### check-breaking

Detects breaking changes and ensures they're marked with `!`:

```yaml
- name: Get changed crates
  id: changed
  run: |
    CHANGED_FILES=$(git diff --name-only origin/main...HEAD)
    # ... parse to get crate names ...

- name: Check breaking changes for modified crates
  run: |
    for crate in ${{ steps.changed.outputs.crates }}; do
      cargo semver-checks --package "$crate" --baseline-rev origin/main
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

## Release Branch Update Workflow (`release-branch-update.yml`)

**This is the key CI automation for the release workflow.** It runs automatically when someone pushes to a release branch, keeping RC and final branches in sync.

### Trigger Configuration

```yaml
name: Update Release Branches
on:
  push:
    branches:
      - 'release/*-v[0-9]*.[0-9]*.[0-9]*'  # Match release/crate-v0.1.0

jobs:
  update-derivatives:
    runs-on: ubuntu-latest
    # CRITICAL: Skip if this push was from CI itself (avoid infinite loop)
    if: github.actor != 'github-actions[bot]'
```

**Branch pattern explanation:**
- `release/*-v[0-9]*.[0-9]*.[0-9]*` matches `release/apollo-errors-v0.2.0`
- Does NOT match `release/apollo-errors-v0.2.0-rc` (has additional `-rc`)
- Does NOT match `release/apollo-errors-v0.2.0-final` (ends with `-final`)

**Infinite loop prevention:**
- When CI updates derivative branches, it pushes commits
- Those pushes would trigger this workflow again
- The `github.actor != 'github-actions[bot]'` condition breaks the cycle

### What It Does

```mermaid
sequenceDiagram
    participant Dev as Developer
    participant GH as GitHub
    participant CI as CI Workflow
    participant Tool as apollo-build-tools
    participant Git as Git

    Dev->>GH: Push to release/foo-v0.1.0
    GH->>CI: Trigger workflow
    CI->>CI: Check actor != bot

    CI->>Tool: release update release/foo-v0.1.0

    Note over Tool,Git: Update RC Branch (Reset)
    Tool->>Git: Reset RC branch to release branch
    Tool->>Tool: Bump versions to -rc.N
    Tool->>Tool: Roll up changelog entries
    Tool->>Git: Commit and push RC branch

    Note over Tool,Git: Update Final Branch (Merge)
    Tool->>Git: Checkout final branch
    Tool->>Git: Merge release branch into final
    Tool->>Tool: Smart-merge new changelog entries
    Tool->>Git: Commit and push final branch
```

### RC Branch Update (Reset)

The RC branch is **reset** on every push:

1. **Reset to release branch state**
2. **Determine RC number** by scanning existing tags (`-rc.1`, `-rc.2`, etc.)
3. **Bump versions** to `-rc.N` in all Cargo.toml files
4. **Roll up changelogs** from `changelogs/` directory
5. **Commit and push**

This ensures the RC branch always reflects the current release branch state with fresh version bumps.

### Final Branch Update (Smart Merge)

The final branch is **merged** (not reset) to preserve changelog curation:

1. **Checkout final branch**
2. **Merge release branch** into final (regular merge, not rebase)
3. **Smart-merge changelogs**:
   - Parse existing CHANGELOG.md sections
   - Roll up new entries from `changelogs/` directory
   - Add new entries to existing sections (sorted by type)
   - **Preserve existing entry text** (manual edits are kept)
4. **Commit and push**

### Smart Changelog Merge Algorithm

```
For each change_type in [Breaking, Features, Fixes, Other]:
    existing_entries = final_branch.changelog[version][change_type]
    new_entries = rolled_up_from_changelogs_dir[change_type]

    for entry in new_entries:
        if entry.title not in existing_entries:
            # Add new entry in sorted position
            existing_entries.insert(entry)
        else:
            # Entry already exists, keep existing text (preserve edits)
            pass
```

This allows release managers to curate changelog entries without losing their work when new fixes are added.

## Release Workflow (`release.yml`)

Manually triggered to create release branches. This is the starting point for a new release.

```yaml
on:
  workflow_dispatch:
    inputs:
      crate:
        description: 'Crate to release'
        required: true
      dry_run:
        description: 'Preview release (no actual changes)'
        default: true
```

### Jobs

1. **plan** - Generate and display the release plan
2. **preview** - Show what would be created (dry-run only)
3. **create** - Create release branches and PR (when dry_run=false)

### What It Does

When executed with `dry_run=false`:
1. Runs `release prepare <crate>` to create all three branches
2. Opens PR from final branch to release branch
3. Displays next steps for testing and publishing

## Publish Workflow (`release-branch.yml`)

Manually triggered to tag and publish releases.

```yaml
on:
  workflow_dispatch:
    inputs:
      branch:
        description: 'Branch to publish (e.g., release/apollo-errors-v0.2.0-rc for RC)'
        required: true
      dry_run:
        description: 'Preview only (no actual tags pushed)'
        default: false
```

### Publishing RC Releases

Pass the RC branch name (e.g., `release/apollo-errors-v0.2.0-rc`):
1. Tags are created with `-rc.N` suffix
2. GitHub releases are marked as pre-release

### Publishing Final Releases

Pass the release branch name (e.g., `release/apollo-errors-v0.2.0`):
1. Final version tags are created
2. GitHub releases include the curated changelog

## Workflow Diagram

```mermaid
flowchart TD
    subgraph PR["Pull Request"]
        PRT[PR Opened] --> PRWF
    end

    subgraph PRWF["pr.yml"]
        LC[lint-commits]
        CB[check-breaking]
        B[build]
        D[doc]
        LC & CB --> B & D
    end

    PRWF --> AllPass{All pass?}
    AllPass -->|Yes| Merge[Merge to main]

    subgraph Release["Release Management"]
        Prepare[release prepare] --> Branches[3 branches + PR created]

        Branches --> DevPush[Developer pushes fix]
        DevPush --> RBUW["release-branch-update.yml"]
        RBUW --> UpdatedBranches[RC reset, Final merged]

        UpdatedBranches --> MergeFinal[Merge Final PR]
        MergeFinal --> RW["release.yml<br/>(publish)"]
    end
```

## Permissions

### Required Permissions

```yaml
permissions:
  contents: write      # Push commits, tags, branches
  pull-requests: write # Create/update PRs
```

### Token Usage

- `GITHUB_TOKEN` is used for all operations
- No additional secrets required for standard releases
- `CARGO_REGISTRY_TOKEN` needed for crates.io publishing (stored as secret)

## Caching

Both workflows use caching to speed up builds:

```yaml
- name: Cache apollo-build-tools binary
  uses: actions/cache@v4
  with:
    path: target/release/apollo-build-tools
    key: apollo-build-tools-${{ runner.os }}-${{ hashFiles('apollo-build-tools/**/*.rs', 'Cargo.lock') }}

- name: Cache Rust dependencies
  uses: Swatinem/rust-cache@v2
  with:
    shared-key: build-tools-${{ runner.os }}
```

## Troubleshooting

### Infinite Loop in Update Workflow

**Symptom**: `release-branch-update.yml` runs repeatedly

**Cause**: The actor check isn't working or a different bot account is being used

**Fix**: Ensure the workflow has the `if: github.actor != 'github-actions[bot]'` condition and CI is using the standard `GITHUB_TOKEN`

### RC Branch Not Updated

**Symptom**: Push to release branch doesn't update RC branch

**Causes**:
1. Push was from bot account (intentionally skipped)
2. Branch name doesn't match pattern
3. Workflow failed (check Actions tab)

**Debug**: Check the workflow run logs in the Actions tab

### Changelog Not Preserved

**Symptom**: Manual changelog edits are lost after CI update

**Cause**: Smart merge failed to match entries

**Fix**: Ensure entry titles are consistent. The merge algorithm matches by the first line (entry title).

### Final PR Conflicts

**Symptom**: Final PR has merge conflicts

**Cause**: Final branch was manually modified in a way that conflicts with release branch changes

**Fix**: Resolve conflicts manually, or delete final branch and let CI recreate it

## Customizing Workflows

### Adding Jobs

```yaml
jobs:
  existing-job:
    # ...

  new-job:
    runs-on: ubuntu-latest
    needs: [existing-job]  # Optional dependency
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
