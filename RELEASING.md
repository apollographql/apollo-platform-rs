# Release Flow

This document describes the end-to-end release process for apollo-platform-rs. Releases are semi-automated: a human initiates each phase, CI handles the mechanical work.

## Branch Model

For a release of `apollo-errors@0.2.0`, three branches are created:

```mermaid
gitGraph
   commit id: "work on main"
   commit id: "more work"

   branch "release/apollo-errors@0.2.0"
   checkout "release/apollo-errors@0.2.0"
   commit id: "branch created by release start"

   branch "release/apollo-errors@0.2.0-final"
   checkout "release/apollo-errors@0.2.0-final"
   commit id: "CI: version bumps + changelog rollup"

   checkout "release/apollo-errors@0.2.0"
   commit id: "cherry-pick: optional fix"
   checkout "release/apollo-errors@0.2.0-final"
   merge "release/apollo-errors@0.2.0" id: "CI: re-rolls changelog"
   commit id: "human: curate changelog"
   checkout "release/apollo-errors@0.2.0"
   merge "release/apollo-errors@0.2.0-final" id: "human: merge final PR"
   commit id: "CI: tags + cargo publish"

   checkout main
   merge "release/apollo-errors@0.2.0" id: "human: merge reconciliation PR"
```

| Branch | Created by | Purpose | Lifetime |
|---|---|---|---|
| `release/{crate}@{version}` | `release start` | Source of truth for the release | Permanent |
| `release/{crate}@{version}-final` | CI | Holds version bumps and rolled-up changelog | Permanent (merged into release via PR) |
| `release/{crate}@{version}-rc` | RC workflow | RC testing snapshot | Ephemeral — reset on each new RC |

---

## Full Sequence

```mermaid
flowchart TD
    A([Developer: commits + changesets on main]) --> B

    B[Human: apollo-build-tools release start] --> C
    C[CI: release-branches workflow\ncreates final branch, bumps versions,\nrolls up changesets, opens final PR] --> D

    D{Fixes needed?}
    D -- Yes --> E[Human: cherry-pick to release branch]
    E --> F[CI: release-branches workflow\nupdates final branch + PR automatically]
    F --> D
    D -- No --> G

    G{RC needed?}
    G -- Yes --> H[Human: apollo-build-tools release rc]
    H --> I[CI: release-rc workflow\ncreates RC branch, runs CI,\npushes RC tags, publishes RC to crates.io]
    I --> J{RC passes?}
    J -- No, fix needed --> E
    J -- Yes --> K
    G -- No --> K

    K[Human: optionally curate CHANGELOG.md\non final branch] --> L
    L[Human: merge final PR\nfinal → release branch] --> M

    M[Human: apollo-build-tools release finish] --> N
    N[CI: release-publish workflow\nruns CI, pushes tags, publishes to crates.io,\ncreates GitHub releases, opens reconciliation PR,\npublishes docs, notifies Slack] --> O

    O[Human: merge reconciliation PR\nrelease branch → main] --> P([Release complete])

    style B fill:#dbeafe
    style H fill:#dbeafe
    style K fill:#dbeafe
    style L fill:#dbeafe
    style M fill:#dbeafe
    style O fill:#dbeafe
```

Blue nodes are human actions. Everything else is automated.

---

## Phase 1 — Start the Release

**Human action**: `apollo-build-tools release start <crate> [--version=X.Y.Z]`

The tool:
1. Analyses commits since the last release tag to determine the version bump (feat → minor, fix/perf → patch, `!` → major)
2. Identifies co-releasing crates: any crate with an unpinned (`path = ...`) dependency on the releasing crate must release together
3. Calculates bumps for co-releasing crates
4. Shows a release plan for confirmation
5. Pushes `release/{crate}@{version}` to origin, which triggers the `release-branches` workflow

**`release-branches` workflow** (triggered by push to `release/**`):

```mermaid
sequenceDiagram
    participant RB as release branch
    participant CI as release-branches workflow
    participant FB as final branch
    participant GH as GitHub

    RB->>CI: push triggers workflow
    CI->>CI: apollo-build-tools release publish-external-deps
    Note over CI: publishes any git-dep crates to crates.io first
    CI->>FB: create/reset release/{crate}@{version}-final
    CI->>FB: bump Cargo.toml versions
    CI->>FB: roll up changesets → CHANGELOG.md
    CI->>FB: re-pin git dependencies to released tags
    CI->>GH: open/update final PR (final → release branch)
```

The workflow also re-runs on every push to the release branch (e.g. cherry-picks), keeping the final branch and PR up to date automatically. Manual edits to `CHANGELOG.md` on the final branch are preserved via smart-merge.

---

## Phase 2 — Release Candidate (Optional)

**Human action**: `apollo-build-tools release rc` or trigger **Release RC** workflow in GitHub UI.

Creates a disposable RC snapshot for downstream consumers to test against. Each invocation resets the RC branch to a clean state — there is no cumulative state between RCs.

```mermaid
sequenceDiagram
    participant H as Human
    participant CI as release-rc workflow
    participant RC as RC branch
    participant Reg as crates.io

    H->>CI: trigger (Release RC workflow)
    CI->>RC: create/reset release/{crate}@{version}-rc
    CI->>RC: set versions to {version}-rc.N
    CI->>RC: roll up changesets
    CI->>CI: run full CI matrix (Linux + macOS)
    alt CI passes
        CI->>CI: push RC tags ({crate}@{version}-rc.N)
        CI->>Reg: cargo publish RC versions
    else CI fails
        CI-->>H: workflow fails, no tags pushed
    end
```

Tags are only pushed if CI passes. RC branches are ephemeral: a new `release rc` call discards the previous one.

Consumers reference an RC like any pre-release version:

```toml
apollo-errors = "0.2.0-rc.1"
```

Cargo does not resolve pre-release versions automatically — the version must be specified exactly.

---

## Phase 3 — Publish

**Prerequisites**: the final PR must be merged into the release branch before triggering this.

**Human action**: `apollo-build-tools release finish` or trigger **Release Publish** workflow in GitHub UI.

```mermaid
sequenceDiagram
    participant H as Human
    participant CI as release-publish workflow
    participant Reg as crates.io
    participant GH as GitHub
    participant Slack

    H->>CI: trigger (Release Publish workflow)
    CI->>CI: run full CI matrix (Linux + macOS)
    alt CI passes
        CI->>GH: push release tags ({crate}@{version})
        CI->>Reg: cargo publish final versions
        CI->>GH: create GitHub releases with changelog notes
        CI->>GH: open reconciliation PR (release branch → main)
        CI->>GH: publish documentation
        CI->>Slack: send release notification
    else CI fails
        CI-->>H: workflow fails, tags not pushed, nothing published
    end

    H->>GH: review and merge reconciliation PR
```

Tags are only pushed after CI passes. Nothing is published if CI fails.

---

## Phase 4 — Reconciliation

After publish, CI opens a PR merging the release branch back into main. **This must be merged** to complete the release — it brings version bumps, the curated changelog, re-pinned dependencies, and any cherry-picked fixes back to main.

---

## Changesets

Every PR that modifies a library crate must include a changeset file for each affected crate:

```
crates/{crate-name}/changesets/{slug}.md
```

Format:

```yaml
---
type: feat          # feat | fix | perf | refactor | docs | test | chore | ...
description: One-line user-visible summary of the change
related_prs: [123]  # optional
---

Optional body — extended description, migration notes, examples.
Use **bold** instead of headings.
```

At release time, changesets are rolled up into `CHANGELOG.md` grouped by type and deleted. The `type` field determines both the version bump and the section heading in the changelog.

---

## Dependency Model

Internal workspace dependencies live in `[workspace.dependencies]` of the root `Cargo.toml`. Individual crates inherit them with `{ workspace = true }`. Whether a dependency is pinned or unpinned is determined by whether the workspace entry has a `version` field:

| Declaration in `[workspace.dependencies]` | Meaning | Release behaviour |
|---|---|---|
| `apollo-cache = { path = "..." }` | Unpinned — no released version | Must release together with `apollo-cache` |
| `apollo-cache = { path = "...", version = "0.1.0" }` | Pinned — locked to a specific release | Releases independently |

When `apollo-cache` is released, any crate with an unpinned dependency on it is automatically included in the release at whatever version bump its own commits warrant (at least patch). After release, the workspace entry gains the new version, pinning the dependency.

---

## Subcommand Reference

### User-facing

| Command | What it does |
|---|---|
| `release plan <crate>` | Preview what would be released: crates, versions, commits |
| `release start <crate>` | Create release branch and trigger CI setup |
| `release rc [branch]` | Cut an RC: create RC branch, run CI, push RC tags if CI passes |
| `release finish [branch]` | Trigger publish workflow after final PR is merged |
| `release abort [branch]` | Delete release, final, and RC branches (PRs auto-close) |

### CI-only (not shown in `--help`)

| Command | When | What it does |
|---|---|---|
| `release publish-external-deps <branch>` | release-branches workflow | Publishes git-dep crates to crates.io before bumping versions |
| `release branch-releases <branch>` | release-branches workflow | Reads releases from the final PR body; writes `releases=...` or `skip=true` to `$GITHUB_OUTPUT` |
| `release update --releases=... --create-pr` | release-branches workflow | Bumps versions, rolls up changesets, creates/updates final PR |
| `release rc-create` | release-rc workflow | Creates RC branch with `-rc.N` versions; writes `rc_branch=...` and `rc_sha=...` to `$GITHUB_OUTPUT`. Refuses once the final PR has merged or a final tag exists |
| `release rc-tag --commit <sha>` | release-rc workflow (after CI) | Pushes RC tags on the commit `rc-create` produced |
| `release tag --push` | release-publish workflow (after CI) | Pushes final tags |
| `release cargo-publish` | release-rc and release-publish workflows | Publishes crates to crates.io |
| `release github-release` | release-publish workflow | Creates GitHub releases with changelog notes |
| `release reconcile` | release-publish workflow (Merge Back job) | Opens PR from `reconcile/<name>` merging the release back → main |
| `release slack-message` | release-publish workflow | Sends Slack notification |
