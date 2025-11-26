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
| `changelog` | Changelog management |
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

### release branch create

Create a new release with all three branches.

```bash
apollo-build-tools release prepare <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release (interactive selection if not specified)

**Options:**
- `--dry-run` - Preview changes without making them
- `-version={version}` - Create the release branch with a specific version, or tries to figure this out using semver.

**What it creates:**
- `release/{crate}-v{version}` - Main release branch
- `release/{crate}-v{version}-rc` - RC branch
- `release/{crate}-v{version}-final` - Final branch with rollup changelog and version bump
- PR from `release/{crate}-v{version}-final` to `release/{crate}-v{version}` 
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

### release publish

Tag and publish a release. **Primarily used by CI.**

```bash
apollo-build-tools release publish <BRANCH> [OPTIONS]
```

**Arguments:**
- `<BRANCH>` - Release branch name

**Options:**
- `--dry-run` - Create local branch and tags but skip push

---

**What it does:**
1. Tags the branch appropriately depending on if it is a rc or final release.
2. If we are publishing to crates then it does so.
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

## Changelog Commands

### changelog generate

Generate a changelog entry using AI.

```bash
apollo-build-tools changelog generate [CRATE]
```

---

### changelog list

List pending changelog entries.

```bash
apollo-build-tools changelog list [CRATE]
```

---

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
