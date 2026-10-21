# PR Validation

When a pull request is opened, Release Planner validates commits, changesets, and checks for breaking changes.

## Validation Flow

```mermaid
flowchart TD
    PR[PR Opened/Updated]

    subgraph S0["0. Changeset Validation"]
        CS0{Bypass checkbox<br/>checked?}
        CS1[Identify changed crates]
        CS2{Crates<br/>changed?}
        CS3{Changeset<br/>exists?}
        CS4{Valid<br/>format?}
        CS5{Breaking flag<br/>matches title?}
        CS0 -->|Yes| SKIP0[Skip]
        CS0 -->|No| CS1
        CS1 --> CS2
        CS2 -->|No| SKIP0
        CS2 -->|Yes| CS3
        CS3 -->|No| FAIL0[FAIL]
        CS3 -->|Yes| CS4
        CS4 -->|No| FAIL0
        CS4 -->|Yes| CS5
        CS5 -->|No| FAIL0
    end

    subgraph S1["1. Title Validation"]
        TV1[✓ Follows conventional format?]
        TV2[✓ Type is valid?]
        TV3[✓ Has description?]
        TV4{Valid?}
        TV1 --> TV2 --> TV3 --> TV4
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

    PR --> S0
    CS5 -->|Yes| S1
    SKIP0 --> S1
    TV4 -->|No| FAIL
    TV4 -->|Yes| S2
    S2 --> S3
    BC4 -->|No| S4
    BC6 -->|No| FAIL
    BC6 -->|Yes| S4
    S4 --> PASS
```

## Changeset Validation

### What's Checked

1. **Changeset exists** - If library crates are modified, a changeset file is required
2. **Format is valid** - YAML frontmatter with `type` and `description` fields
3. **Breaking flag matches** - If changeset has `!`, PR title must also have `!`
4. **Body is safe to copy** - No `#` to `####` headings at any depth (`#####` and `######`
   are allowed), no unclosed code blocks or Mermaid diagrams, and the body renders the same
   once the rollup writes it into `CHANGELOG.md`. Errors name the
   changeset and the line to fix; `just changeset-preview <crate>` shows the rendered entry.

Release PRs run `--changelogs` instead, which applies the code block and Mermaid checks to
the release's section of each `CHANGELOG.md` the PR changes.

### Required Format

```yaml
---
type: feat
description: add support for custom serializers
---

Optional longer description.
```

See [Changesets](./changesets.md) for complete format documentation.

### Bypass Checkbox

If your PR doesn't require a changeset (e.g., CI fixes, internal refactoring), add this checkbox to your PR description:

```markdown
- [x] No changeset required
```

When checked, changeset validation is skipped with a note explaining why.

### Dependency Bot Updates

PRs opened by the dependency bot skip changeset validation when every changed file is a `Cargo.toml`, `Cargo.lock` or `.github/workflows/` file and the title isn't marked breaking. Name the bot's GitHub login in `.build-tools/config.toml`:

```toml
[actors.dependency-bot]
login = "svc-secops"
```

Use the login GitHub shows as the PR author, not the bot's display name. Any other author, a change to source files, or a `!` in the title needs a changeset as usual.

### When It Fails

**Missing changeset:**

```
Missing Changeset File

This PR changes the following crates but no changeset file was found:
- apollo-errors

How to fix:
Add a changeset file at `<crate>/changesets/<description>.md`
```

**Invalid format:**

```
Invalid Changeset Format

apollo-errors/changesets/my-change.md:
- Missing required field: `description`
- Invalid type: `feature` (use `feat` instead)
```

**Breaking flag mismatch:**

```
Changeset Breaking Flag Mismatch

The PR title indicates a breaking change (`!`), but the changeset file is not.
Update your changeset to use `type: feat!` instead of `type: feat`.
```

## Title Validation

### What's Checked

The PR title must match conventional commit format:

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

## Breaking Change Validation

### Process

1. **Choose the crates to check**: the title's scope when it names a crate. Otherwise every changed crate, and, when the scope isn't a crate (such as `deps`), every crate that inherits (`workspace = true`) a `[workspace.dependencies]` entry changed in the root `Cargo.toml`. A breaking title needs a changeset for each of those crates too.
2. **Find baseline tag** for each crate
3. **Run cargo-semver-checks** against baseline
4. **Check PR title and changeset** for `!` marker if breaking

### When It Passes

```
$ apollo-build-tools check pr

Checking apollo-cache for breaking changes against apollo-cache@0.1.0...
No breaking changes detected in apollo-cache.
```

Or with properly marked breaking changes:

```
$ apollo-build-tools check pr

Checking apollo-cache for breaking changes against apollo-cache@0.1.0...
cargo-semver-checks output:
[... breaking change details ...]
Breaking changes detected and properly marked with '!' in title and changeset.
```

### When It Fails

```
$ apollo-build-tools check pr

Error: cargo-semver-checks detected breaking changes in apollo-cache,
but neither PR title nor changeset are marked with '!'.

Please:
1. Add '!' to your PR title (e.g., 'feat!:' instead of 'feat:')
2. Add '!' to your changeset type (e.g., 'type: feat!' instead of 'type: feat')
```

### First Release

If no baseline tag exists:

```
No previous release tag found for apollo-new-crate. Skipping semver check.
```

### Merge-Back PRs

A merge-back PR, titled `chore(reconcile): …`, skips this check, as well as the body and changeset checks. It carries the release's version bumps and changelogs back to the trunk; each change it releases was already checked on its own PR.

## Fixing Validation Failures

### Missing Changeset

Create a changeset file:

```bash
# Create changesets directory if needed
mkdir -p apollo-errors/crates/apollo-errors/changesets

# Create changeset file
cat > apollo-errors/crates/apollo-errors/changesets/my-change.md << 'EOF'
---
type: feat
description: add new feature
---

Optional longer description.
EOF
```

### Invalid Changeset Format

Update the changeset to use correct YAML frontmatter:

```yaml
---
type: feat        # Required: conventional commit type
description: ...  # Required: short description
---
```

### Breaking Flag Mismatch

Ensure both PR title and changeset agree on breaking status:

- **If breaking:** PR title should be `feat!:` and changeset should have `type: feat!`
- **If not breaking:** Neither should have `!`

### Invalid PR Title

Update your PR title to follow conventional commit format.

## Local Testing

Run validation locally before pushing:

```bash
# Validate PR title and changesets
apollo-build-tools check pr --title --changesets

# Full validation including body
apollo-build-tools check pr --title --body --changesets

# Validate commits
apollo-build-tools check commits

# Run all CI checks
just ci
```

## PR Checklist

Before requesting review:

- [ ] PR title follows conventional format
- [ ] Changeset file exists with valid format (or bypass checkbox checked)
- [ ] Breaking changes are marked with `!` in both title and changeset
- [ ] `just ci` passes (fmt, clippy, test, doc)
