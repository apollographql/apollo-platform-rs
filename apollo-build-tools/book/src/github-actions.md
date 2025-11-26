# GitHub Actions

This page documents the GitHub Actions workflows used for CI/CD.

## Workflows Overview

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `main.yml` | Push to main | Run CI on main branch |
| `pr.yml` | Pull Request | Validate commits, changesets, build & test |
| `release-branch-update.yml` | Push to release branch | Auto-update final branch and create PR |
| `release-rc.yml` | Manual dispatch | Create RC branch and tags |
| `release-publish.yml` | Manual dispatch | Publish final release (tags + GitHub releases) |

## Workflow Files

```
.github/
└── workflows/
    ├── main.yml                  # CI on main branch
    ├── pr.yml                    # PR validation
    ├── release-branch-update.yml # Auto-update final branch (push-triggered)
    ├── release-rc.yml            # Create RC release (manual)
    └── release-publish.yml       # Publish final release (manual)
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

**This is the key CI automation for the release workflow.** It runs automatically when someone pushes to a release branch, creating/updating the final branch and opening the release PR.

### Trigger Configuration

```yaml
name: Update Release Branches
on:
  push:
    branches:
      - 'release/**'
      - '!release/**-rc'
      - '!release/**-final'
```

**Branch pattern explanation:**
- Matches `release/apollo-errors-v0.2.0` (main release branch)
- Does NOT match `release/apollo-errors-v0.2.0-rc` (excluded)
- Does NOT match `release/apollo-errors-v0.2.0-final` (excluded)

**Infinite loop prevention:**
- Skips if the release is already complete (commit message starts with `release:`)
- Skips if the push was from `github-actions[bot]`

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
    CI->>CI: Check not already released
    CI->>CI: Check actor != bot

    CI->>Tool: release update release/foo-v0.1.0

    Note over Tool,Git: Update Final Branch
    Tool->>Git: Create or checkout final branch
    Tool->>Tool: Bump versions to final
    Tool->>Tool: Roll up changelog entries
    Tool->>Tool: Convert path deps to git+tag
    Tool->>Git: Commit and push final branch

    CI->>GH: Create/update PR (final → release)
```

### Final Branch Update

The final branch is created or updated on each push:

1. **Create/checkout final branch** from release branch
2. **Bump versions** to final (no `-rc` suffix)
3. **Roll up changesets** from `changesets/` directory into CHANGELOG.md
4. **Convert dependencies** from path to git+tag format
5. **Commit and push**

If the final branch already exists, changes are merged (preserving changelog curation).

## RC Workflow (`release-rc.yml`)

Manually triggered to create an RC release with tags.

```yaml
on:
  workflow_dispatch:
    inputs:
      branch:
        description: 'Release branch (e.g., release/apollo-errors-v0.1.0)'
        required: true
      dry_run:
        description: 'Preview mode (no actual changes)'
        default: false
```

### What It Does

1. Creates/resets the RC branch from the release branch
2. Bumps versions to `-rc.N` (N determined from existing RC tags)
3. Rolls up changelog entries
4. Creates and pushes RC tags (e.g., `apollo-errors-v0.1.0-rc.1`)
5. Runs CI on the RC branch

## Publish Workflow (`release-publish.yml`)

Manually triggered to publish a final release after the final PR is merged.

```yaml
on:
  workflow_dispatch:
    inputs:
      branch:
        description: 'Release branch to publish (e.g., release/apollo-errors-v0.1.0)'
        required: true
```

### What It Does

1. **CI Phase**: Creates tags locally, runs full CI with those tags
2. **Publish Tags**: If CI passes, pushes tags to the remote
3. **Create Releases**: Creates GitHub releases with changelog content

## Workflow Diagram

```mermaid
flowchart TD
    subgraph Development
        Dev[Make Changes] --> PR[Open PR]
        PR --> CI[pr.yml runs]
        CI --> Merge[Merge to main]
    end

    subgraph Release["Release Flow"]
        Prepare[release prepare] --> RelBranch[release branch created]
        RelBranch --> AutoCI[release-branch-update.yml]
        AutoCI --> FinalBranch[final branch + PR created]

        FinalBranch --> NeedRC{Need RC?}
        NeedRC -->|Yes| RCWorkflow[release-rc.yml]
        RCWorkflow --> RCTags[RC tags pushed]
        RCTags --> TestRC[Test RC]
        TestRC --> MoreFixes{More fixes?}
        MoreFixes -->|Yes| CherryPick[Cherry-pick to release]
        CherryPick --> AutoCI
        MoreFixes -->|No| MergeFinal

        NeedRC -->|No| MergeFinal[Merge Final PR]
        MergeFinal --> Publish[release-publish.yml]
        Publish --> Done[Tags + GitHub Releases]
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
