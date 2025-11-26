# CLI Reference

Complete reference for all Release Planner commands.

## Global Options

```
release-planner [OPTIONS] <COMMAND>

Options:
  --workspace <PATH>  Path to workspace root (defaults to current directory)
  -h, --help          Print help
```

## Commands

### plan

Generate a release plan for a crate.

```bash
release-planner plan <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release

**Options:**
- `--cascade <bool>` - Include dependents in the release plan (default: true)
- `--format <FORMAT>` - Output format: `text` or `json` (default: text)

**Examples:**

```bash
# Basic release plan
release-planner plan apollo-cache

# JSON output for scripting
release-planner plan apollo-cache --format json

# Without cascading to dependents
release-planner plan apollo-cache --cascade false
```

**Output (text):**
```
Release Plan

1. apollo-cache 0.1.0 → 0.2.0 (minor: 2 new feature(s)) ←
   - feat(apollo-cache): add TTL support
   - feat(apollo-cache): add statistics

2. apollo-cache-memory 0.1.0 → 0.1.1 (patch: dependency update)

Total: 2 crate(s) to release
```

**Output (json):**
```json
{
  "items": [
    {
      "name": "apollo-cache",
      "current_version": "0.1.0",
      "new_version": "0.2.0",
      "bump_level": "Minor",
      "reason": "2 new feature(s)",
      "commits": [...],
      "is_dependency_bump": false
    }
  ],
  "primary_crate": "apollo-cache"
}
```

---

### release

Execute a release (update versions, create tags).

```bash
release-planner release <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to release

**Options:**
- `--dry-run` - Perform a dry run without making changes
- `--no-tags` - Skip creating git tags

**Examples:**

```bash
# Preview release
release-planner release apollo-cache --dry-run

# Execute release
release-planner release apollo-cache

# Release without tags (for testing)
release-planner release apollo-cache --no-tags
```

---

### validate-commits

Validate commits follow conventional commit format.

```bash
release-planner validate-commits [OPTIONS]
```

**Options:**
- `--base <REF>` - Base ref to compare against (default: origin/main)

**Examples:**

```bash
# Validate commits since origin/main
release-planner validate-commits

# Validate against a specific branch
release-planner validate-commits --base origin/develop
```

**Output (success):**
```
All commits follow conventional commit format.
```

**Output (failure):**
```
Found 2 invalid commit(s):

Commit abc1234 does not follow conventional format:
  added new feature

Commit def5678 does not follow conventional format:
  fixed the bug
```

---

### check-breaking

Check if breaking changes are properly marked.

```bash
release-planner check-breaking <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to check

**Options:**
- `--base <REF>` - Base ref to compare against (default: last tag)

**Examples:**

```bash
# Check against last release tag
release-planner check-breaking apollo-cache

# Check against specific ref
release-planner check-breaking apollo-cache --base apollo-cache-v0.1.0
```

**Output (no breaking changes):**
```
Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
No breaking changes detected in apollo-cache.
```

**Output (breaking changes, properly marked):**
```
Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
cargo-semver-checks output:
[... semver-checks output ...]
Breaking changes detected and properly marked with '!' in commits.
```

**Output (breaking changes, NOT marked):**
```
Error: cargo-semver-checks detected breaking changes in apollo-cache, but no commits are marked with '!'.
Please mark breaking changes with '!' in the commit type (e.g., 'feat!:', 'fix!:').

Baseline: apollo-cache-v0.1.0
Run `cargo semver-checks --package apollo-cache --baseline-rev apollo-cache-v0.1.0` for details.
```

---

### changelog

Generate changelog for a crate.

```bash
release-planner changelog <CRATE> [OPTIONS]
```

**Arguments:**
- `<CRATE>` - The crate to generate changelog for

**Options:**
- `--version <VERSION>` - Version for the changelog header

**Examples:**

```bash
# Generate changelog with "Unreleased" header
release-planner changelog apollo-cache

# Generate changelog for specific version
release-planner changelog apollo-cache --version 0.2.0
```

**Output:**
```markdown
## [0.2.0] - 2025-01-15

### Features
- Add TTL support for cache entries (#123)
- Add cache statistics (#124)

### Bug Fixes
- Fix memory leak in LRU eviction (#125)
```

---

### list

List all crates in the workspace.

```bash
release-planner list [OPTIONS]
```

**Options:**
- `--format <FORMAT>` - Output format: `text` or `json` (default: text)

**Examples:**

```bash
# Text output
release-planner list

# JSON output
release-planner list --format json
```

**Output (text):**
```
apollo-cache v0.1.0
apollo-cache-memory v0.1.0
apollo-cache-redis v0.1.0
apollo-clients v0.1.0
...
```

---

### graph

Show dependency graph.

```bash
release-planner graph [CRATE] [OPTIONS]
```

**Arguments:**
- `[CRATE]` - Crate to show dependencies for (optional)

**Options:**
- `--reverse` - Show reverse dependencies (dependents)

**Examples:**

```bash
# Full workspace graph
release-planner graph

# Dependencies of a crate
release-planner graph apollo-cache-memory

# Dependents of a crate
release-planner graph apollo-cache --reverse
```

**Output (full graph):**
```
Workspace Dependency Graph:

apollo-cache v0.1.0
  Used by:
    - apollo-cache-memory
    - apollo-cache-redis

apollo-cache-memory v0.1.0
  Dependencies:
    - apollo-cache

apollo-cache-redis v0.1.0
  Dependencies:
    - apollo-cache
```

**Output (dependents):**
```
Crates that depend on apollo-cache:
  - apollo-cache-memory
  - apollo-cache-redis
```

---

## Justfile Commands

For convenience, these commands are wrapped in the justfile:

| Just Command | Equivalent |
|--------------|------------|
| `just release-plan <crate>` | `cargo run -p release-planner -- plan <crate>` |
| `just release-plan-json <crate>` | `cargo run -p release-planner -- plan <crate> --format json` |
| `just release <crate>` | `cargo run -p release-planner -- release <crate>` |
| `just release-dry-run <crate>` | `cargo run -p release-planner -- release <crate> --dry-run` |
| `just lint-commits` | `cargo run -p release-planner -- validate-commits` |
| `just check-breaking <crate>` | `cargo run -p release-planner -- check-breaking <crate>` |
| `just changelog <crate>` | `cargo run -p release-planner -- changelog <crate>` |
| `just list-crates` | `cargo run -p release-planner -- list` |
| `just dep-graph` | `cargo run -p release-planner -- graph` |
| `just deps <crate>` | `cargo run -p release-planner -- graph <crate>` |
| `just dependents <crate>` | `cargo run -p release-planner -- graph <crate> --reverse` |

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success |
| 1 | Error (invalid input, validation failure, etc.) |
