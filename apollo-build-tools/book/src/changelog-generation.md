# Changelog Generation

Release Planner automatically generates changelogs from conventional commits, grouped by change type.

## Changelog Format

Generated changelogs follow this structure:

```markdown
## [0.2.0] - 2025-01-15

### Breaking Changes
- Change return type of `get` method to Result (#123)

### Features
- Add TTL support for cache entries (#124)
- Add cache statistics API (#125)

### Bug Fixes
- Fix memory leak in LRU eviction (#126)
- Handle empty input gracefully (#127)

### Performance
- Optimize hot path in cache lookup (#128)
```

## Section Ordering

Sections appear in this order (if commits exist for that type):

1. **Breaking Changes** - All commits with `!` marker
2. **Features** - `feat:` commits (non-breaking)
3. **Bug Fixes** - `fix:` commits (non-breaking)
4. **Performance** - `perf:` commits (non-breaking)
5. **Other Changes** - Other relevant commits

Commits for `docs`, `style`, `test`, `ci`, `chore`, and `build` are excluded from the changelog.

## PR Number Extraction

PR numbers are extracted from commit descriptions and included in the changelog:

```
# Commit
feat(apollo-cache): add TTL support (#124)

# Changelog entry
- Add TTL support (#124)
```

If the PR number is already in the description, it's not duplicated.

## Generating Changelogs

### Via CLI

```bash
# Generate changelog to stdout
release-planner changelog apollo-cache

# With specific version header
release-planner changelog apollo-cache --version 0.2.0
```

### Via Justfile

```bash
just changelog apollo-cache
just changelog apollo-cache 0.2.0
```

## Example Output

Given these commits:

```
feat(apollo-cache)!: redesign Cache trait
feat(apollo-cache): add async support (#101)
fix(apollo-cache): handle concurrent access (#102)
fix(apollo-cache): correct error message
perf(apollo-cache): optimize serialization (#103)
docs(apollo-cache): update README
test(apollo-cache): add integration tests
```

The generated changelog:

```markdown
## [0.2.0] - 2025-01-15

### Breaking Changes
- Redesign Cache trait

### Features
- Add async support (#101)

### Bug Fixes
- Handle concurrent access (#102)
- Correct error message

### Performance
- Optimize serialization (#103)
```

Note:
- The `docs` and `test` commits are excluded
- The breaking change is in its own section
- PR numbers are preserved

## Changelog File Location

During release, changelogs are written to each crate's directory:

```
apollo-cache-rs/crates/apollo-cache/CHANGELOG.md
```

### Prepending to Existing Changelog

If a CHANGELOG.md already exists, new entries are prepended:

```markdown
# Changelog

## [0.3.0] - 2025-02-01    ← New entry added here

### Features
- ...

## [0.2.0] - 2025-01-15    ← Previous entry

### Features
- ...
```

## Implementation Details

### Commit Filtering

Only commits affecting the specific crate are included:

```rust
if commit.affects_crate(crate_name) {
    // Include in changelog
}
```

This uses the commit scope to filter:
- `feat(apollo-cache): ...` → only for `apollo-cache`
- `feat: ...` → could affect any crate

### Date Format

Dates use ISO 8601 format: `YYYY-MM-DD`

```rust
let date = Utc::now().format("%Y-%m-%d");
```

### Description Formatting

Commit descriptions are used directly with minimal processing:
- Leading lowercase is preserved
- PR numbers in parentheses are preserved
- The description is trimmed

## Customization

Currently, the changelog format is fixed. Future enhancements might include:

- Template customization
- Additional sections
- Link generation for issues/PRs
- Author attribution

## Best Practices

### Write Good Commit Descriptions

The commit description becomes the changelog entry:

```bash
# Good - clear, user-focused
feat(apollo-cache): add support for custom serializers

# Bad - implementation-focused
feat(apollo-cache): refactor serialize module to use trait objects
```

### Include PR Numbers

PR numbers help users find more context:

```bash
feat(apollo-cache): add TTL support (#123)
```

### Use Scopes Consistently

Scopes ensure commits appear in the right changelog:

```bash
feat(apollo-cache): ...        # In apollo-cache changelog
feat(apollo-cache-memory): ... # In apollo-cache-memory changelog
feat: ...                      # May appear in multiple changelogs
```

### Breaking Changes Need Context

For breaking changes, consider adding body text (not currently shown in changelog, but useful for git history):

```bash
git commit -m "feat(apollo-cache)!: change Cache trait to async

BREAKING CHANGE: All Cache implementations must now be async.
Migrate by adding `async` to trait methods and `.await` to calls.

Migration example:
  // Before
  impl Cache for MyCache {
      fn get(&self, key: &str) -> Option<Value> { ... }
  }

  // After
  impl Cache for MyCache {
      async fn get(&self, key: &str) -> Option<Value> { ... }
  }
"
```
