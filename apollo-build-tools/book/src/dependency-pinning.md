# Dependency Pinning

This workspace uses a **pinned dependency model** to ensure reproducible builds and explicit release coordination between crates.

## The Two States

Every internal workspace dependency exists in one of two states:

### Pinned (Default)

A pinned dependency uses a specific tagged release:

```toml
[dependencies]
apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.1.0" }
```

**When pinned:**
- Builds use the exact code from that git tag
- The crate is **independent** - it can be released without releasing its dependency
- Builds are reproducible across machines and time

### Unpinned

An unpinned dependency uses the local path:

```toml
[dependencies]
apollo-errors-core = { path = "../apollo-errors-core" }
```

**When unpinned:**
- Builds use the current local code
- The crate **must be released together** with its dependency
- Signals "I need unreleased changes from this crate"

## Why This Model?

### Problem: Cascading Releases

In a traditional workspace where all crates use path dependencies:

1. You change `apollo-errors-core`
2. All crates depending on it (directly or transitively) must be released
3. A small fix in a core crate triggers releases of 10+ crates

### Solution: Explicit Coordination

With pinned dependencies:

1. You change `apollo-errors-core`
2. **Only** `apollo-errors-core` needs to be released
3. Dependent crates continue using the previous tagged version
4. When a dependent crate **needs** the new feature, it unpins and releases together

This gives you control over when crates release together.

## When to Unpin

Unpin a dependency when:

1. **You need new functionality** from the dependency that hasn't been released
2. **You're fixing a bug** that requires a coordinated fix across crates
3. **You're making a breaking change** that requires updates in dependent crates

**Do NOT unpin** just because a dependency has unreleased changes. Only unpin if you actually need those changes.

## How to Unpin

### Manual Process

1. Edit the dependent crate's `Cargo.toml`
2. Change from git+tag to path:

```toml
# Before (pinned)
apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.1.0" }

# After (unpinned)
apollo-errors-core = { path = "../apollo-errors-core" }
```

3. Commit the change:

```bash
git commit -m "chore(apollo-errors): unpin apollo-errors-core for ErrorContext feature"
```

## How Pinning Affects Releases

### Releasing with All Pinned Dependencies

```
apollo-errors-core has: feat(core): add new API
apollo-errors depends on core via: git+tag (pinned)
```

**Release plan:**
```
1. apollo-errors-core 0.1.0 → 0.2.0 (minor: new feature)

Total: 1 crate to release
```

Only `apollo-errors-core` releases. `apollo-errors` stays on 0.1.0 and continues using `apollo-errors-core-v0.1.0`.

### Releasing with Unpinned Dependencies

```
apollo-errors-core has: feat(core): add ErrorContext trait
apollo-errors has:
  - Unpinned dep to apollo-errors-core (path)
  - feat(errors): implement ErrorContext
```

**Release plan:**
```
1. apollo-errors-core 0.1.0 → 0.2.0 (minor: new feature)
2. apollo-errors 0.1.0 → 0.2.0 (minor: new feature)

Total: 2 crates to release
```

Both release together. After release, `apollo-errors` is re-pinned to `apollo-errors-core-v0.2.0`.

## Post-Release Re-Pinning

After a release completes, **all crates** with unpinned dependencies to the released crates get re-pinned - even crates that weren't part of the release.

### Example: Partial Re-Pinning

```
apollo-errors-core is being released (0.1.0 → 0.2.0)

Crates with unpinned deps to apollo-errors-core:
  - apollo-errors (part of release) → re-pinned to v0.2.0
  - apollo-errors-derive (NOT part of release) → also re-pinned to v0.2.0
```

This ensures that after a release:
1. Released crates have their dependencies pinned to new versions
2. Non-released crates with unpinned deps also get pinned to the new versions
3. No crates are left with stale unpinned dependencies

### What Gets Updated

**Before release:**
```toml
# In apollo-errors/Cargo.toml (part of release)
apollo-errors-core = { path = "../apollo-errors-core" }

# In apollo-errors-derive/Cargo.toml (NOT part of release)
apollo-errors-core = { path = "../apollo-errors-core" }
```

**After release:**
```toml
# In apollo-errors/Cargo.toml
apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.2.0" }

# In apollo-errors-derive/Cargo.toml
apollo-errors-core = { git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors-core-v0.2.0" }
```

Both crates now use the pinned version, even though only `apollo-errors` was released.

## Transitive Unpinning

When you unpin a dependency, you may need to unpin transitively:

```
apollo-errors-core (has changes)
       ↓
apollo-errors-derive (depends on core)
       ↓
apollo-errors (depends on derive)
```

If `apollo-errors` needs the new `apollo-errors-core` changes:

1. Unpin `apollo-errors-core` in `apollo-errors-derive`
2. Unpin `apollo-errors-derive` in `apollo-errors`
3. Now all three will release together

## Build Performance

Git dependencies are cached by Cargo in `~/.cargo/git/`. After the first fetch, subsequent builds use the cache without network access.

If you need to force a fresh fetch:
```bash
cargo clean
cargo update
```

## Validation

The release tooling validates dependency states:

```bash
# Check for issues
apollo-build-tools release validate

# Warnings:
# - Unpinned dependencies to crates with no changes (probably should re-pin)
# - Pinned dependencies to non-existent tags (broken build)
```

## External vs Internal Dependencies

This pinning model only applies to **internal workspace crates**.

**External dependencies** (tokio, serde, etc.) continue to use the standard `{ workspace = true }` pattern:

```toml
[dependencies]
# External - uses workspace version
tokio = { workspace = true }
serde = { workspace = true }

# Internal - explicit pinned/unpinned state
apollo-errors-core = { git = "...", tag = "..." }  # or { path = "..." }
```

## Example Scenarios

### Scenario 1: Independent Feature

You add a feature to `apollo-cache` that doesn't need changes in `apollo-cache-memory`:

```bash
# Just make your changes, dependencies stay pinned
git commit -m "feat(cache): add statistics API"
# Release only affects apollo-cache
```

### Scenario 2: Coordinated Feature

You add a feature to `apollo-cache` and need to use it in `apollo-cache-memory`:

```bash
# 1. Make changes to apollo-cache
git commit -m "feat(cache): add CacheStats trait"

# 2. Unpin in apollo-cache-memory
# Edit Cargo.toml: change to path = "../apollo-cache"
git commit -m "chore(cache-memory): unpin apollo-cache"

# 3. Use the feature
git commit -m "feat(cache-memory): implement CacheStats"

# Release will include both crates
```

### Scenario 3: Already Unpinned

The dependency is already unpinned (someone else unpinned it earlier):

```bash
# Just make your changes - no need to unpin again
git commit -m "feat(cache-memory): use new CacheStats API"
```

### Scenario 4: Unpinned But Not Releasing

You unpinned a dependency but decide not to release your crate yet:

```bash
# apollo-cache is released
# apollo-cache-memory has unpinned dep to apollo-cache but no changes

# After release:
# - apollo-cache-memory is NOT released
# - apollo-cache-memory's dep is re-pinned to new apollo-cache version
# - apollo-cache-memory can now be released independently later
```

## Troubleshooting

### "Dependency not found" during build

The pinned tag might not exist. Either:
- The tag was deleted
- The crate was never released at that version

**Fix:** Check available tags and update to a valid one:
```bash
git tag -l "apollo-errors-core-*"
```

### "Version mismatch" errors

Your local code has changes that conflict with the pinned version.

**Fix:** Either:
- Unpin to use local code: `{ path = "..." }`
- Or revert local changes to match the pinned version

### Release includes unexpected crates

Check for unintentional unpinned dependencies:
```bash
apollo-build-tools release validate
```

Re-pin any dependencies that don't need to be unpinned.
