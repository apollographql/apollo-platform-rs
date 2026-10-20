# GitHub Actions

This page documents the GitHub Actions workflows used for CI/CD.

## Workflows Overview

| Workflow | Trigger | Purpose |
|----------|---------|---------|
| `main.yml` | Push to main | Run CI on main branch |
| `pr-validate.yml` | Pull Request (incl. edits) | Validate commits, title, body, changesets |
| `pr.yml` | Pull Request (code changes) | Build & test |
| `release-prep.yml` | Dispatched by `release start`; push to release branch | Create the release branch, then keep its prep branch and PR up to date |
| `release-rc.yml` | Dispatched by `release rc` | Create RC branch and tags |
| `release-ship.yml` | Dispatched by `release ship` | Publish final release (tags + GitHub releases) |
| `release-merge-back.yml` | A check finishes on a `reconcile/` branch; manual dispatch | Merge the merge-back PR with `release ci land` |
| `release-cleanup.yml` | A merge-back PR merges; manual dispatch | Delete the release's branches with `release ci cleanup` |

## Workflow Files

```
.github/
└── workflows/
    ├── main.yml                  # CI on main branch
    ├── pr-validate.yml           # PR validation (triggers on edits)
    ├── pr.yml                    # PR CI (does not trigger on edits)
    ├── release-prep.yml          # Create the release branch; update its prep branch
    ├── release-rc.yml            # Create RC release
    ├── release-ship.yml          # Publish final release
    ├── release-merge-back.yml    # Merge the merge-back PR once checks pass
    └── release-cleanup.yml       # Delete a finished release's branches
```

## PR Workflows

PR validation is split into two workflows to prevent CI status from being invalidated when PR descriptions are edited:

### PR Validation (`pr-validate.yml`)

Triggers on: `opened`, `synchronize`, `reopened`, **`edited`**

Validates PR metadata that users might need to fix without pushing code:
- Commit messages follow conventional format
- PR title and body are valid
- Changesets are present (for library changes)

### PR CI (`pr.yml`)

Triggers on: `opened`, `synchronize`, `reopened` (NOT `edited`)

Runs the full CI suite:
- Format check (`cargo fmt`)
- Clippy lints
- Tests
- Doc build

By excluding `edited` from PR CI triggers, changing the PR title or description won't invalidate CI status.

## Prep Workflow (`release-prep.yml`)

**This is the key CI automation for the release workflow.** `release start` dispatches it with the release's slug in its `release` input to create the release branch, and it runs again whenever someone pushes to a release branch, creating or updating the prep branch and opening the prep PR.

### Trigger Configuration

```yaml
name: Release Prep
on:
  push:
    branches:
      - 'release/**'
      - '!release/**-rc'
      - '!release/**-prep'
```

**Branch pattern explanation:**
- Matches `release/jolly-farmer` (main release branch)
- Does NOT match `release/jolly-farmer-rc` (excluded)
- Does NOT match `release/jolly-farmer-prep` (excluded)

**Infinite loop prevention:**
- Skips if the release is already complete (commit message starts with `release:`)
- Skips if the push was made by the release app, whose login is set in the
  `RELEASE_BOT_LOGIN` repository variable (for example `my-app[bot]`). The job
  fails with an error naming the variable when it is unset. `policy apply` sets
  it from `[policy.variables]` in `.build-tools/config.toml`, which gives it the
  release app's `login`.

### What It Does

```mermaid
sequenceDiagram
    participant Dev as Developer
    participant GH as GitHub
    participant CI as CI Workflow
    participant Tool as apollo-build-tools
    participant Git as Git

    Dev->>GH: Push to release/jolly-farmer
    GH->>CI: Trigger workflow
    CI->>CI: Check not already released
    CI->>CI: Check actor != RELEASE_BOT_LOGIN

    CI->>Tool: release ci prep --create-pr

    Note over Tool,Git: Update Prep Branch
    Tool->>Git: Create or checkout prep branch
    Tool->>Tool: Bump versions to final
    Tool->>Tool: Roll up changelog entries
    Tool->>Tool: Convert path deps to git+tag
    Tool->>Git: Commit and push prep branch

    CI->>GH: Create/update PR (prep → release)
```

### Prep Branch Update

The prep branch is created or updated on each push:

1. **Create/checkout prep branch** from release branch
2. **Bump versions** to final (no `-rc` suffix)
3. **Roll up changesets** from `changesets/` directory into CHANGELOG.md
4. **Convert dependencies** from path to git+tag format
5. **Commit and push**

If the prep branch already exists, changes are merged (preserving changelog curation).

## RC Workflow (`release-rc.yml`)

Manually triggered to create an RC release with tags.

```yaml
on:
  workflow_dispatch:
    inputs:
      release:
        description: 'Release slug (e.g. jolly-farmer for release/jolly-farmer)'
        required: true
      dry_run:
        description: 'Preview mode (no actual changes)'
        default: false
```

### What It Does

1. Refuses if the release's prep PR has merged or a final tag exists, naming which
2. Creates/resets the RC branch from the release branch
3. Bumps versions to `-rc.N` (N determined from existing RC tags)
4. Rolls up changelog entries and pushes the RC commit
5. Runs CI on that commit
6. Creates and pushes RC tags (e.g., `apollo-errors@0.1.0-rc.1`) on that commit,
   even if the RC branch has moved since, then publishes it

## Ship Workflow (`release-ship.yml`)

Dispatched by `release ship` to publish a final release after the prep PR is merged.

```yaml
on:
  workflow_dispatch:
    inputs:
      release:
        description: 'Release slug (e.g. jolly-farmer for release/jolly-farmer)'
        required: true
```

### What It Does

1. **CI Phase**: Creates tags locally, runs full CI with those tags. Alongside it,
   checks that the release app has the [permissions](#permissions) the release needs
2. **Publish Tags**: If both pass, pushes tags to the remote
3. **Create Releases**: Creates GitHub releases with changelog content

## Workflow Diagram

```mermaid
flowchart TD
    subgraph Development
        Dev[Make Changes] --> PR[Open PR]
        PR --> CI[PR workflows run]
        CI --> Merge[Merge to main]
    end

    subgraph Release["Release Flow"]
        Prepare[release prepare] --> RelBranch[release branch created]
        RelBranch --> AutoCI[release-prep.yml]
        AutoCI --> FinalBranch[prep branch + PR created]

        FinalBranch --> NeedRC{Need RC?}
        NeedRC -->|Yes| RCWorkflow[release-rc.yml]
        RCWorkflow --> RCTags[RC tags pushed]
        RCTags --> TestRC[Test RC]
        TestRC --> MoreFixes{More fixes?}
        MoreFixes -->|Yes| CherryPick[Cherry-pick to release]
        CherryPick --> AutoCI
        MoreFixes -->|No| MergeFinal

        NeedRC -->|No| MergeFinal[Merge Prep PR]
        MergeFinal --> Publish[release-ship.yml]
        Publish --> Done[Tags + GitHub Releases]
    end
```

## Concurrency

Each release workflow has a concurrency group keyed on the release branch, so
only one run of a workflow works on a given release at a time. A new run
queues behind the one in progress rather than cancelling it.

## Permissions

### The release app

The release workflows act as a GitHub App, the release app, rather than with
`GITHUB_TOKEN`. Each job creates an installation token for it with
`actions/create-github-app-token`, from the repository variable
`AUTOMATION_APP_CLIENT_ID` and the repository secret `AUTOMATION_APP_PRIVATE_KEY`.

Shipping a release, merging it back and cleaning up its branches need these
repository permissions on the app's installation:

| Permission | Access | Used to |
|---|---|---|
| Contents | Read and write | Push tags and branches, create GitHub releases, merge the merge-back PR and delete the release's branches |
| Pull requests | Read and write | Open the merge-back PR and find a release's PRs |
| Checks | Read and write | Record the merge-back commit with the `Release: merge-back` check run, and read the required checks on it |
| Commit statuses | Read | Read required checks that report as commit statuses |

The scheduled `Repository rules` workflow uses the same app with read-only
permissions; see `policy check` in the [CLI reference](cli-reference.md). The app
is never given Administration: write, so that workflow can't see who some ruleset
bypass entries are. `policy check` lists those entries as warnings, which don't
fail the check.

### Checking them before a release ships

The **Check Release App Permissions** job in `release-ship.yml` creates a token
that asks for exactly the permissions above. GitHub refuses to create a token
with a permission the installation doesn't have, so a missing permission fails
this job, and the workflow stops before it pushes a tag. The check writes
nothing to the repository.

When the job fails, its error lists the permissions. Add the missing one in the
app's settings, then have an organization owner accept the change on the
installation: GitHub doesn't give an installation an app's new permissions
until then. Re-run the workflow.

### Other secrets

- `CARGO_REGISTRY_TOKEN` publishes crates to crates.io.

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

**Symptom**: `release-prep.yml` runs repeatedly

**Cause**: The `RELEASE_BOT_LOGIN` repository variable doesn't match the account that pushes release commits

**Fix**: Check that `RELEASE_BOT_LOGIN` in `[policy.variables]` of `.build-tools/config.toml` resolves to the pusher shown in the workflow run (for example `my-app[bot]`), then run `apollo-build-tools policy apply` to set it

### RC Branch Not Updated

**Symptom**: Push to release branch doesn't update RC branch

**Causes**:
1. Push was from bot account (intentionally skipped)
2. Branch name doesn't match pattern
3. Workflow failed (check Actions tab)

**Debug**: Check the workflow run logs in the Actions tab

### Changelog Entry Added Twice

**Symptom**: After a CI update, an entry you edited on the prep branch appears again in its original wording

**Cause**: The changeset reached the prep branch again, for example because it was restored on the release branch. CI skips only an exact copy of an entry already in the section.

**Fix**: Delete the duplicate entry on the prep branch.

### Prep PR Conflicts

**Symptom**: The Release Prep run fails with "Merging release/<name> into release/<name>-prep conflicts in:" and pushes nothing

**Cause**: The release branch changed lines that were also edited on the prep branch

**Fix**: Run the commands the error lists: merge `origin/release/<name>` into the prep branch locally, resolve the conflicts and push. Then re-run the failed run, which adds the changelog entries for the release branch's new changesets. Deleting the prep branch instead loses every edit made on it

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
- `Validate PR`
- `Test (linux)`
- `Test (macos)`
