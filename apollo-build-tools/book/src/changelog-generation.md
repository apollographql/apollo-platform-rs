# Changelog Generation

apollo-build-tools automatically generates changelogs from changesets, grouped by change type.

## Changelog Format

Generated changelogs follow this structure:

```markdown
## [0.2.0]

### 💥 Breaking Changes

#### change return type of `get` method to Result ([#123](https://github.com/owner/repo/pull/123)) by @alice


### ✨ Features

#### add TTL support for cache entries ([#124](https://github.com/owner/repo/pull/124)) by @bob

#### add cache statistics API ([#125](https://github.com/owner/repo/pull/125)) by @alice, @bob


### 🐛 Bug Fixes

#### fix memory leak in LRU eviction ([#126](https://github.com/owner/repo/pull/126)) by @alice


### ⚡ Performance

#### optimize hot path in cache lookup ([#128](https://github.com/owner/repo/pull/128)) by @bob
```

## Section Ordering

Sections appear in this order (if changesets exist for that type):

| Order | Section | Emoji | Applies To |
|-------|---------|-------|------------|
| 1 | Breaking Changes | 💥 | Any type with `!` marker |
| 2 | Features | ✨ | `feat` changesets |
| 3 | Bug Fixes | 🐛 | `fix` changesets |
| 4 | Performance | ⚡ | `perf` changesets |
| 5 | Documentation | 📚 | `docs` changesets |
| 6 | Other Changes | 🔧 | `refactor`, `style`, `test`, `chore`, `build`, `ci`, `revert` |

## Entry Format

Each changelog entry is an H4 heading with:

```markdown
#### <description> ([#PR](link)) by @author1, @author2

Optional body content with more details...
```

Components:
- **Description**: From the changeset's `description` field
- **PR Link**: Full GitHub link to the pull request
- **Authors**: GitHub handles extracted from the PR

If a change was cherry-picked, a note is added:
```markdown
*Cherry-picked from [#123](https://github.com/owner/repo/pull/123)*
```

## Generating Changelogs

### Via CLI

```bash
# Preview changelog for a crate
apollo-build-tools changeset preview apollo-cache

# With specific version header
apollo-build-tools changeset preview apollo-cache --version 0.2.0
```

### Via Justfile

```bash
just changeset-preview apollo-cache
just changeset-preview apollo-cache 0.2.0
```

## Example Output

Given these changesets in `apollo-cache/changesets/`:

**`add-async-support.md`:**
```markdown
---
type: feat
description: add async support
---
```

**`fix-concurrent-access.md`:**
```markdown
---
type: fix
description: handle concurrent access
---
```

**`redesign-cache-trait.md`:**
```markdown
---
type: feat!
description: redesign Cache trait
---

Migration: Replace `impl Cache` with `impl AsyncCache`.
```

The generated changelog:

```markdown
## [0.2.0]

### 💥 Breaking Changes

#### redesign Cache trait ([#101](https://github.com/owner/repo/pull/101)) by @alice

Migration: Replace `impl Cache` with `impl AsyncCache`.


### ✨ Features

#### add async support ([#102](https://github.com/owner/repo/pull/102)) by @bob


### 🐛 Bug Fixes

#### handle concurrent access ([#103](https://github.com/owner/repo/pull/103)) by @alice
```

Note:
- The breaking change is in its own section (from `feat!`)
- PR numbers are full clickable links
- Authors are attributed
- Body content from the changeset is preserved

## Changelog File Location

During release, changelogs are written to each crate's directory:

```
crates/apollo-cache/CHANGELOG.md
```

### Prepending to Existing Changelog

If a CHANGELOG.md already exists, new entries are prepended:

```markdown
# Changelog

All notable changes to **apollo-cache** will be documented in this file.

## [0.3.0]    ← New entry added here

### ✨ Features

#### ...


## [0.2.0]    ← Previous entry

### ✨ Features

#### ...
```

## Smart Merging

When the prep branch is updated, apollo-build-tools adds the new changesets' entries to the release's section of each `CHANGELOG.md`:

- **Each entry goes under its type's heading**, after the entries already there. A missing heading is added in the usual order (breaking changes, features, bug fixes, performance, documentation, other), next to the headings it sorts between.
- **Everything else stays as you left it**: older releases, introductions, custom sections, code blocks, quotes, HTML and edited entries.
- **An entry already in the section isn't added again.** Only an exact copy counts; a new entry whose description appears inside another entry is still added.

This means you can safely edit the changelog on the prep branch and your changes won't be lost when CI updates it.

## Best Practices

### Write Good Changeset Descriptions

The description becomes the changelog entry:

```yaml
# Good - clear, user-focused
description: add support for custom serializers

# Bad - implementation-focused
description: refactor serialize module to use trait objects
```

### Include Body for Context

For significant changes, add body content:

```markdown
---
type: feat
description: add connection pooling
---

Connections are now pooled and reused across requests.
The default pool size is 10, configurable via `Config::pool_size()`.
```

### Breaking Changes Need Migration Info

For breaking changes, include migration guidance in the body:

```markdown
---
type: feat!
description: change Cache trait to async
---

**Migration:**
- Add `async` to all trait method implementations
- Add `.await` to all cache method calls

```rust
// Before
impl Cache for MyCache {
    fn get(&self, key: &str) -> Option<Value> { ... }
}

// After
impl Cache for MyCache {
    async fn get(&self, key: &str) -> Option<Value> { ... }
}
```
```
