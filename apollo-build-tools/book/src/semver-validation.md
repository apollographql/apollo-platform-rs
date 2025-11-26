# Semver Validation

Release Planner integrates with [cargo-semver-checks](https://github.com/obi1kenobi/cargo-semver-checks) to validate that breaking changes are properly marked.

## Why Semver Validation?

Developers might accidentally introduce breaking changes without realizing:

- Removing a public function
- Changing a function signature
- Removing a public struct field
- Changing a trait's required methods

cargo-semver-checks automatically detects these by comparing the public API between versions.

## How It Works

### Baseline Comparison

Since these crates aren't published to crates.io, we use git tags as the baseline:

```bash
cargo semver-checks --package apollo-cache --baseline-rev apollo-cache-v0.1.0
```

The `--baseline-rev` flag tells cargo-semver-checks to:
1. Check out the code at that git tag
2. Build the crate's public API
3. Compare against the current code
4. Report any breaking changes

### Integration Flow

```mermaid
flowchart TD
    Start([check_breaking_changes])
    FindTag[Find last release tag<br/>git tag -l crate-v*]
    NoTag{Tag exists?}
    Skip[Skip check<br/>first release]
    RunSemver[Run cargo-semver-checks<br/>--baseline-rev TAG]
    Breaking{Breaking<br/>changes?}
    CheckCommits[Check commits for ! marker]
    HasMarker{Has !<br/>marker?}
    Fail[Fail with error]
    Success([Success])

    Start --> FindTag
    FindTag --> NoTag
    NoTag -->|No| Skip --> Success
    NoTag -->|Yes| RunSemver
    RunSemver --> Breaking
    Breaking -->|No| Success
    Breaking -->|Yes| CheckCommits
    CheckCommits --> HasMarker
    HasMarker -->|No| Fail
    HasMarker -->|Yes| Success
```

## Tag Format

Release tags follow the format:

```
{crate-name}-v{version}
```

Examples:
- `apollo-cache-v0.1.0`
- `apollo-cache-v1.2.3`
- `apollo-errors-core-v0.5.0`

## Breaking Changes Detected

cargo-semver-checks detects many types of breaking changes:

### Function Changes
- Function removed
- Function parameter added/removed
- Return type changed
- Function made private

### Struct Changes
- Public field removed
- Field type changed
- Struct made private
- Required field added to non-exhaustive struct

### Trait Changes
- Required method added
- Method signature changed
- Trait made private
- Associated type changed

### Enum Changes
- Variant removed
- Variant field changed
- Enum made private

## Example: Breaking Change Not Marked

Scenario: A developer removes a deprecated function without marking it as breaking.

```rust
// Before (v0.1.0)
pub fn deprecated_function() { ... }

// After
// Function removed entirely
```

Commit message:
```
feat: clean up deprecated code
```

When CI runs:
```
$ release-planner check-breaking apollo-cache

Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
cargo-semver-checks output:
--- failure function_missing: public function removed ---
   Description: A publicly-visible function has been removed.
   ...

Error: cargo-semver-checks detected breaking changes in apollo-cache,
but no commits are marked with '!'.
Please mark breaking changes with '!' in the commit type (e.g., 'feat!:', 'fix!:').

Baseline: apollo-cache-v0.1.0
Run `cargo semver-checks --package apollo-cache --baseline-rev apollo-cache-v0.1.0` for details.
```

### Fix

Amend the commit with the breaking change marker:

```bash
git commit --amend -m "feat!: remove deprecated function"
```

## Example: Breaking Change Properly Marked

```rust
// Before (v0.1.0)
pub trait Cache {
    fn get(&self, key: &str) -> Option<Value>;
}

// After
pub trait Cache {
    fn get(&self, key: &str) -> Result<Option<Value>, Error>;  // Changed!
}
```

Commit message:
```
feat(apollo-cache)!: return Result from Cache::get for error handling
```

When CI runs:
```
$ release-planner check-breaking apollo-cache

Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
cargo-semver-checks output:
--- failure trait_method_signature_changed ---
   ...

Breaking changes detected and properly marked with '!' in commits.
```

The check passes because the commit has `!`.

## First Release

For crates without a previous release tag:

```
$ release-planner check-breaking apollo-new-crate

No previous release tag found for apollo-new-crate. Skipping semver check.
```

There's nothing to compare against, so the check is skipped.

## Manual Checking

You can run cargo-semver-checks directly:

```bash
# Check against last tag
cargo semver-checks --package apollo-cache --baseline-rev apollo-cache-v0.1.0

# Check against specific commit
cargo semver-checks --package apollo-cache --baseline-rev abc1234

# Check against branch
cargo semver-checks --package apollo-cache --baseline-rev origin/main
```

## Limitations

cargo-semver-checks may not detect all breaking changes:

- Behavioral changes (same API, different behavior)
- Changes to unsafe invariants
- Changes to panic conditions
- Changes to error conditions

These require manual review and proper commit messages.

## Configuration

cargo-semver-checks can be configured in `Cargo.toml`:

```toml
[package.metadata.cargo-semver-checks]
# Override the default baseline
# (usually not needed since we use --baseline-rev)
```

## Troubleshooting

### "No previous release tag found"

The crate hasn't been released yet. This is expected for new crates.

### "Baseline failed to build"

The code at the baseline tag might not compile. Possible causes:
- Dependency resolution issues
- Missing features
- Build script failures

Try building at that tag manually:
```bash
git checkout apollo-cache-v0.1.0
cargo build -p apollo-cache
```

### False Positives

Sometimes cargo-semver-checks reports issues that aren't actually breaking:
- Internal module restructuring
- Re-exports changing

If you're confident it's a false positive, discuss with the team before proceeding.
