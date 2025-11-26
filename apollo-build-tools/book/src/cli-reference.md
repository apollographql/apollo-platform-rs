# CLI Reference

Complete reference for all apollo-build-tools commands.

## Global Options

```
apollo-build-tools [OPTIONS] <COMMAND>

Options:
  --workspace <PATH>  Path to workspace root (defaults to current directory)
  -h, --help          Print help
```

## Commands Overview

| Command | Description |
|---------|-------------|
| `release` | Release management (planning, branch workflow) |
| `workspace` | Workspace utilities (list crates, dependency graph) |
| `validate` | Validation commands (commit format) |
| `changeset` | Changeset management (generate, list) |
| `changelog` | Changelog management (preview, rollup) |
| `pr` | Pull request management |

---

## Release Commands

### release plan

Generate a release plan for a crate.

```bash
apollo-build-tools release plan <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release (interactive selection if not specified)

**Options:**
- `--format <FORMAT>` - Output format: `text` or `json` (default: text)

---

### release prepare

Prepare a release by creating the main release branch and pushing it to origin.
CI will automatically create the RC and final branches and open the PR.

```bash
apollo-build-tools release prepare <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release (interactive selection if not specified)

**Options:**
- `--dry-run` - Create local branch but skip push
- `--version <VERSION>` - Create the release branch with a specific version (calculated from commits if not specified)
- `--ref <REF>` - Git ref to create the release from (default: current branch, typically `main`)

**What it creates:**
- `release/{crate}-v{version}` - Main release branch (pushed to origin)

**What CI creates automatically:**
- `release/{crate}-v{version}-rc` - RC branch (ephemeral, reset by CI on each push)
- `release/{crate}-v{version}-final` - Final branch with rollup changelog and version bump
- PR from `release/{crate}-v{version}-final` to `release/{crate}-v{version}`

**Example - releasing from a specific tag:**
```bash
apollo-build-tools release prepare apollo-errors --ref v1.0.0 --version 1.0.1
```

---

### release update

Update RC and final branches from current release branch state. **Primarily used by CI.**

```bash
apollo-build-tools release update <BRANCH> [OPTIONS]
```

**Arguments:**
- `<BRANCH>` - Release branch name (e.g., `release/apollo-errors-v0.2.0`)

**Options:**
- `--dry-run` - Preview changes without making them

**What it does:**
1. **RC Branch**: Resets or creates the RC branch to the current release branch. Changelog is rolled up and versions are bumped to next RC version (rc tags are searched).   
2. **Final Branch**: Merges release branch into final, smart-merges changelogs

---

### release rc

Tag an RC release. This pushes RC tags which triggers CI to publish.

```bash
apollo-build-tools release rc [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (e.g., `release/apollo-errors-v0.2.0`). The `-rc` suffix is added automatically if not present. Interactive selection if not specified.

**Options:**
- `--dry-run` - Create local tags but skip push

**What it does:**
1. Checks out the RC branch
2. Reads the current RC version from Cargo.toml
3. Creates and pushes git tags for all crates in the release (e.g., `apollo-errors-v0.1.0-rc.1`)
4. CI then creates GitHub releases and publishes to crates.io (if configured)

**Example:**
```bash
# Tag the RC for a release (interactive selection)
apollo-build-tools release rc

# Tag a specific release's RC
apollo-build-tools release rc release/apollo-errors-v0.1.0
```

---

### release publish

Tag and publish a final release. **Primarily used by CI.**

```bash
apollo-build-tools release publish <BRANCH> [OPTIONS]
```

**Arguments:**
- `<BRANCH>` - Release branch name

**Options:**
- `--dry-run` - Create local tags but skip push

**What it does:**
1. Tags the release branch with final version tags
2. CI then creates GitHub releases and publishes to crates.io (if configured)

---

### release abort

Abort an in-progress release by deleting all associated branches.

```bash
apollo-build-tools release abort [BRANCH] [OPTIONS]
```

**Arguments:**
- `[BRANCH]` - Release branch name (e.g., `release/apollo-errors-v0.2.0`). Interactive selection if not specified.

**Options:**
- `--dry-run` - Show what would be deleted without making changes

**What it does:**
1. Deletes the main release branch (`release/{crate}-v{version}`)
2. Deletes the RC branch (`release/{crate}-v{version}-rc`)
3. Deletes the final branch (`release/{crate}-v{version}-final`)
4. Any open PRs associated with these branches are automatically closed by GitHub

---

## Workspace Commands

### workspace list

List all crates in the workspace.

```bash
apollo-build-tools workspace list [OPTIONS]
```

**Options:**
- `--format <FORMAT>` - Output format: `text` or `json` (default: text)

---

### workspace graph

Show dependency graph.

```bash
apollo-build-tools workspace graph [CRATE] [OPTIONS]
```

**Arguments:**
- `[CRATE]` - Crate to show dependencies for (optional)

**Options:**
- `--reverse` - Show reverse dependencies (dependents)

---

### workspace select

Interactively select a crate name (for shell integration).

```bash
apollo-build-tools workspace select
```

---

## Validate Commands

### validate commits

Validate commits follow conventional commit format.

```bash
apollo-build-tools validate commits [OPTIONS]
```

**Options:**
- `--base <REF>` - Base ref to compare against (default: origin/main)

---

## Changeset Commands

### changeset generate

Generate a changeset file using AI.

```bash
apollo-build-tools changeset generate [CRATE]
```

---

### changeset list

List pending changesets.

```bash
apollo-build-tools changeset list [CRATE]
```

---

## Changelog Commands

### changelog preview

Preview changelog rollup.

```bash
apollo-build-tools changelog preview <CRATE> [OPTIONS]
```

**Options:**
- `--version <VERSION>` - Version for the changelog header

---

### changelog rollup

Roll up changelog entries into CHANGELOG.md.

```bash
apollo-build-tools changelog rollup <CRATE> [OPTIONS]
```

**Options:**
- `--version <VERSION>` - Version for the changelog header
- `--dry-run` - Preview without modifying files

---

## PR Commands

### pr create

Create a PR with AI-generated conventional commit title.

```bash
apollo-build-tools pr create [OPTIONS]
```

**Options:**
- `--base <BRANCH>` - Base branch (default: main)
- `--draft` - Create as draft PR
- `--crate-path <PATH>` - Crate path for scope

---

### pr validate title

Validate PR title follows conventional commit format.

```bash
apollo-build-tools pr validate title [PR_NUMBER]
```

---

### pr validate body

Validate PR body meets requirements.

```bash
apollo-build-tools pr validate body [PR_NUMBER]
```

---

### pr validate changeset

Validate PR has a changeset file with correct format.

```bash
apollo-build-tools pr validate changeset [PR_NUMBER]
```

**What it validates:**
1. **Changeset exists** - If library crates are modified, a changeset is required
2. **Format is valid** - YAML frontmatter with `type` and `description` fields
3. **Breaking flag matches** - If changeset has `!`, PR title must also have `!`

**Bypass:**

Add `- [x] No changeset required` to PR description to skip validation.

**Required changeset format:**

```yaml
---
type: feat
description: short description
---

Optional longer description.
```

Valid types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`, `revert`

Add `!` after type for breaking changes (e.g., `type: feat!`).

---

## Justfile Commands

For convenience, common commands are wrapped in the justfile:

| Just Command | Description |
|--------------|-------------|
| `just release-plan <crate>` | Generate release plan |
| `just release-prepare <crate>` | Create release branches and PR |
| `just lint-commits` | Validate commit messages |
| `just list-crates` | List workspace crates |
| `just dep-graph` | Show dependency graph |
| `just deps <crate>` | Show crate dependencies |
| `just dependents <crate>` | Show crate dependents |

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Error (invalid input, validation failure, etc.) |
