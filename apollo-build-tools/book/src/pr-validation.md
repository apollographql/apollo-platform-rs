# PR Validation

When a pull request is opened, Release Planner validates commits and checks for breaking changes.

## Validation Flow

```mermaid
flowchart TD
    PR[PR Opened/Updated]

    subgraph S1["1. Commit Validation"]
        CV1[For each commit:]
        CV2[✓ Follows conventional format?]
        CV3[✓ Type is valid?]
        CV4[✓ Has description?]
        CV5{All valid?}
        CV1 --> CV2 --> CV3 --> CV4 --> CV5
    end

    subgraph S2["2. Identify Changed Crates"]
        IC1[Parse changed file paths]
        IC2[Extract crate names]
        IC1 --> IC2
    end

    subgraph S3["3. Breaking Change Validation"]
        BC1[For each changed crate:]
        BC2[Find last release tag]
        BC3[Run cargo-semver-checks]
        BC4{Breaking<br/>changes?}
        BC5[Check for ! marker]
        BC6{Has !?}
        BC1 --> BC2 --> BC3 --> BC4
        BC4 -->|Yes| BC5 --> BC6
    end

    subgraph S4["4. Build & Test"]
        BT1[cargo fmt --check]
        BT2[cargo clippy]
        BT3[cargo build]
        BT4[cargo test]
        BT5[cargo doc]
        BT1 --> BT2 --> BT3 --> BT4 --> BT5
    end

    FAIL([FAIL])
    PASS([PASS])

    PR --> S1
    CV5 -->|No| FAIL
    CV5 -->|Yes| S2
    S2 --> S3
    BC4 -->|No| S4
    BC6 -->|No| FAIL
    BC6 -->|Yes| S4
    S4 --> PASS
```

## Commit Validation

### What's Checked

Every commit message must match:

```
<type>[optional scope][!]: <description>
```

Valid types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`

### Pass Examples

```
✓ feat: add new feature
✓ fix(apollo-cache): correct memory leak
✓ feat!: breaking change to API
✓ refactor(apollo-cache)!: rename module
```

### Fail Examples

```
✗ Added new feature              # Missing type
✗ FEAT: add new feature          # Type must be lowercase
✗ feat add new feature           # Missing colon
✗ feat:add feature               # Missing space after colon
✗ : just a description           # Missing type
```

### Error Output

```
Found 2 invalid commit(s):

Commit abc1234 does not follow conventional format:
  Added new feature

Commit def5678 does not follow conventional format:
  fixed the bug

Please use conventional commit format:
  <type>[scope][!]: <description>

Examples:
  feat: add caching support
  fix(apollo-cache): correct memory leak
  feat!: breaking API change
```

## Breaking Change Validation

### Process

1. **Find changed crates** from file paths
2. **Find baseline tag** for each crate
3. **Run cargo-semver-checks** against baseline
4. **Check commits** for `!` marker if breaking

### When It Passes

```
$ release-planner check-breaking apollo-cache

Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
No breaking changes detected in apollo-cache.
```

Or with properly marked breaking changes:

```
$ release-planner check-breaking apollo-cache

Checking apollo-cache for breaking changes against apollo-cache-v0.1.0...
cargo-semver-checks output:
[... breaking change details ...]
Breaking changes detected and properly marked with '!' in commits.
```

### When It Fails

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

### First Release

If no baseline tag exists:

```
No previous release tag found for apollo-new-crate. Skipping semver check.
```

## Fixing Validation Failures

### Invalid Commit Message

**Option 1: Amend the commit**

```bash
git commit --amend -m "feat(apollo-cache): add TTL support"
git push --force-with-lease
```

**Option 2: Interactive rebase**

```bash
git rebase -i origin/main
# Change 'pick' to 'reword' for commits to fix
# Save and update each commit message
git push --force-with-lease
```

### Unmarked Breaking Change

1. Identify which commit introduced the breaking change
2. Amend that commit to add `!`:

```bash
# If it's the last commit
git commit --amend -m "feat(apollo-cache)!: change Cache trait signature"

# If it's an earlier commit
git rebase -i origin/main
# Mark the commit for rewording
git push --force-with-lease
```

### False Positive from cargo-semver-checks

If cargo-semver-checks reports a breaking change that isn't actually breaking:

1. Verify it's truly a false positive
2. Discuss with the team
3. If agreed, add `!` anyway to acknowledge the detected change

## Local Testing

Run the same checks locally before pushing:

```bash
# Validate commits
just lint-commits

# Check for breaking changes
just check-breaking apollo-cache

# Run all CI checks
just ci
```

## PR Checklist

Before requesting review:

- [ ] All commits follow conventional format
- [ ] Breaking changes are marked with `!`
- [ ] `just lint-commits` passes
- [ ] `just check-breaking <crate>` passes for changed crates
- [ ] `just ci` passes (fmt, clippy, test, doc)

## Bypass (Not Recommended)

There's no official bypass for commit validation. If you need to merge with non-conventional commits:

1. Squash merge with a proper message
2. Use the GitHub PR title as the commit message

However, this loses commit history and is discouraged.
