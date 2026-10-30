# Changesets

Changesets document changes to library crates for the changelog. Every PR that modifies a library crate must include a changeset file describing the change.

## Why Changesets?

Changesets serve several purposes:

1. **Accurate Changelogs** - Each change is documented by the author who best understands it
2. **Breaking Change Tracking** - Breaking changes are explicitly marked
3. **Release Planning** - Changes are collected and rolled up during release

## File Location

Changeset files are placed in a `changesets/` directory within each crate:

```
apollo-errors/
├── crates/
│   └── apollo-errors/
│       ├── changesets/
│       │   └── add-custom-serializers.md
│       ├── src/
│       └── Cargo.toml
```

## Format

Changesets use YAML frontmatter followed by optional body content:

```markdown
---
type: feat
description: add support for custom serializers
---

Adds a new `Serializer` trait that users can implement for custom serialization.

## Usage

```rust
impl Serializer for MySerializer {
    fn serialize(&self, value: &Error) -> String {
        // ...
    }
}
```
```

### Required Fields

| Field | Description |
|-------|-------------|
| `type` | Conventional commit type (see below) |
| `description` | Short description of the change |

### Optional Fields

| Field | Description |
|-------|-------------|
| `related_prs` | Array of related PR numbers |

### Valid Types

| Type | Description | Bump |
|------|-------------|------|
| `feat` | New feature | Minor |
| `fix` | Bug fix | Patch |
| `refactor` | Code refactoring | Patch |
| `perf` | Performance improvement | Patch |
| `docs` | Documentation only | None |
| `test` | Test changes | None |
| `chore` | Build/tooling changes | None |
| `build` | Build system changes | None |
| `ci` | CI configuration | None |
| `style` | Code style changes | None |
| `revert` | Revert previous commit | Varies |

### Breaking Changes

Add `!` after the type to indicate a breaking change:

```markdown
---
type: feat!
description: change Cache trait to async
---

All `Cache` implementations must now be async.

**Migration:** change your implementation from

```rust
impl Cache for MyCache {
    fn get(&self, key: &str) -> Option<Value> { ... }
}
```

to

```rust
impl Cache for MyCache {
    async fn get(&self, key: &str) -> Option<Value> { ... }
}
```
```

Breaking changes always result in a major version bump.

> **No `#` to `####` headings in the body.** `CHANGELOG.md` uses those
> levels for its releases, change types and entries; each changeset becomes
> a `####` entry. A level 1 to 4 heading anywhere in the body, including
> inside a list or a quote, and including underlined (`===`/`---`) headings,
> breaks changelog extraction. Use `#####`, `######` or `**bold**` instead.

The body is copied into `CHANGELOG.md` as written, so it must not break the
file around it:

- **Close every code block.** A fence that is never closed turns the rest of
  the changelog into code.
- **No Mermaid diagrams.** Describe the change in words, or link to
  documentation that shows the diagram.
- **Keep the body self-contained.** An HTML block or comment left open swallows
  the entries that follow it.

## Validation

PR validation checks that:

1. **Changeset exists** - If library crates are modified, a changeset is required
2. **Format is valid** - YAML frontmatter with required fields
3. **Breaking flag matches** - If changeset is breaking, PR title must also be breaking
4. **Body is safe to copy** - No `#` to `####` headings at any depth, no unclosed code
   blocks or Mermaid diagrams, and the body renders the same once the rollup writes it
   into `CHANGELOG.md`

Release PRs check the release's section of each `CHANGELOG.md` they change for
unclosed code blocks and Mermaid diagrams, so hand edits on the prep branch
follow the same rules.

### Bypass

If your PR doesn't require a changeset (e.g., CI fixes, internal refactoring that doesn't affect users), add this checkbox to your PR description:

```markdown
- [x] No changeset required
```

When checked, changeset validation is skipped.

## Examples

### Simple Feature

```markdown
---
type: feat
description: add TTL support for cache entries
---

Cache entries can now have an optional TTL (time-to-live) that automatically
expires them after the specified duration.
```

### Bug Fix

```markdown
---
type: fix
description: handle concurrent access correctly
related_prs: [123]
---

Fixes a race condition when multiple threads access the cache simultaneously.
```

### Breaking Change

```markdown
---
type: refactor!
description: rename `error_metadata` to `error_info`
---

The `error_metadata` function has been renamed to `error_info` for clarity.

**Migration:** replace all calls to `error_metadata()` with `error_info()`.
```

### Documentation Only

```markdown
---
type: docs
description: add examples for custom serializers
---
```

## Best Practices

### Proc Macro Crates

For proc macro crates (e.g., `apollo-errors-derive`), place the changeset in the **main crate** that re-exports the macro (e.g., `apollo-errors`), not in the proc macro crate itself.

```
# Correct - changeset in the main crate
apollo-errors/
├── changesets/
│   └── improve-derive-error-messages.md   ✓
└── Cargo.toml

# Incorrect - changeset in the proc macro crate
apollo-errors-derive/
├── changesets/
│   └── improve-derive-error-messages.md   ✗
└── Cargo.toml
```

**Why?**
- Users depend on the main crate, not the proc macro crate directly
- The main crate's changelog is what users see
- Proc macro crates are implementation details

### Write for Users

Focus on what users need to know:

```markdown
# Good
description: add support for custom error formatters

# Bad
description: refactor formatter module to use trait objects
```

### Include Migration Steps

For breaking changes, always explain how to migrate:

```markdown
---
type: feat!
description: change return type of `get` to Result
---

**Migration:** `Cache::get` now returns `Result` instead of `Option`.

Before:
```rust
if let Some(value) = cache.get("key") { ... }
```

After:
```rust
if let Ok(value) = cache.get("key") { ... }
```
```

### Use Related PRs

Link related PRs when a change spans multiple PRs:

```markdown
---
type: feat
description: add async cache support
related_prs: [100, 101, 102]
---

This is the final PR in a series implementing async cache support.
```

## Changelog Rollup

During release, changesets are automatically rolled up into `CHANGELOG.md`:

1. Entries are grouped by type (Breaking, Features, Fixes, etc.)
2. PR numbers (as full links) and authors are added
3. Changeset files are deleted

The resulting changelog looks like:

```markdown
## [0.2.0]

### 💥 Breaking Changes

#### change return type of `get` to Result ([#123](https://github.com/owner/repo/pull/123)) by @author


### ✨ Features

#### add TTL support for cache entries ([#124](https://github.com/owner/repo/pull/124)) by @bob

#### add custom serializer support ([#125](https://github.com/owner/repo/pull/125)) by @alice


### 🐛 Bug Fixes

#### handle concurrent access correctly ([#126](https://github.com/owner/repo/pull/126)) by @alice
```

See [Changelog Generation](./changelog-generation.md) for full format details.
