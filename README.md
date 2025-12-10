# Apollo Platform RS

Shared Rust libraries for Apollo products.

## Using These Libraries

This is a private repository. To use these libraries as dependencies in your project, you need to configure Cargo to fetch private Git dependencies via SSH.

### 1. Configure Git to use SSH for GitHub

```sh
git config --global url."git@github.com:".insteadOf "https://github.com/"
```

### 2. Configure Cargo to use Git CLI for fetching

Add the following to `.cargo/config.toml` in your project (or `~/.cargo/config.toml` for global configuration):

```toml
[net]
git-fetch-with-cli = true
```

This tells Cargo to use the system Git CLI (which respects your SSH configuration) instead of its built-in libgit2.

### 3. Add the dependency to your `Cargo.toml`

For example:
```toml
[dependencies]
apollo-errors = { version = "0.0.1", git = "https://github.com/apollographql/apollo-platform-rs", tag = "apollo-errors@0.0.1"}
```

## Getting Started

```sh
# List all available commands
just --list

# Run CI checks locally
just ci

# Build everything
just build

# Run tests
just test
```

## Development Workflow

### Creating a PR

```sh
# Create a changeset for your changes (AI-assisted, falls back to template)
just changeset-new

# Preview what the changelog will look like
just changeset-preview

# Create a PR with AI-generated conventional commit title (falls back to manual input)
just pr
```

AI features require one of: `claude`, `codex`, or `gh copilot`. If unavailable, commands fall back to:
- `changeset new` - creates a template changeset for you to fill in
- `pr create` - prompts for manual title input

### Release Workflow

```sh
# Preview what will be released
just release-plan apollo-errors

# Start a release (creates release branch, CI creates PR)
just release-start apollo-errors

# Create an RC for testing (optional)
just release-rc

# After PR is merged, finish the release
just release-finish
```

## Just Commands

Run `just --list` for the full list. Key commands:

### Build & Test

| Command | Description |
|---------|-------------|
| `just build` | Build all targets |
| `just test` | Run all tests |
| `just lint` | Run clippy |
| `just fmt` | Format code |
| `just ci` | Run all CI checks locally |

### Crate-Specific

| Command | Description |
|---------|-------------|
| `just build-crate [name]` | Build a specific crate (interactive if omitted) |
| `just test-crate [name]` | Test a specific crate |
| `just check-crate [name]` | Check a specific crate |

### Changeset Management

| Command | Description |
|---------|-------------|
| `just changeset-new [crate]` | Create a changeset file (AI-assisted) |
| `just changeset-list [crate]` | List pending changesets |
| `just changeset-preview [crate]` | Preview changelog after rollup |

### PR Management

| Command | Description |
|---------|-------------|
| `just pr [base]` | Create a PR with AI-generated title |
| `just pr-draft [base]` | Create a draft PR |
| `just pr-check [number]` | Validate PR title, body, and changesets |

### Release Management

| Command | Description |
|---------|-------------|
| `just release-plan [crate]` | Preview release plan |
| `just release-start [crate]` | Start a release |
| `just release-rc [branch]` | Create an RC release |
| `just release-finish [branch]` | Finish a release |
| `just release-abort [branch]` | Abort a release |

### Documentation

| Command | Description |
|---------|-------------|
| `just book [crate]` | Build mdbook documentation |
| `just book-serve [crate]` | Serve book with hot reload |
| `just doc` | Build rustdoc |
| `just doc-open` | Open rustdoc in browser |

### Workspace Info

| Command | Description |
|---------|-------------|
| `just list-crates` | List all workspace crates |
| `just dep-graph` | Show dependency graph |
| `just deps [crate]` | Show dependencies of a crate |
| `just dependents [crate]` | Show crates that depend on a crate |

## Adding a New Crate

```sh
just new-crate my-crate-name
```

This creates:
- `my-crate-name/justfile` - imports common recipes
- `my-crate-name/src/lib.rs` - crate entry point
- `my-crate-name/book/` - mdbook with shared assets

Then:
1. Add the crate to the workspace `Cargo.toml`
2. Implement the crate in `src/`
3. Write documentation in `book/src/`

## Crate Structure

Each crate follows this standard layout:

```
crate-name/
├── justfile                    # imports build/just/common.just
├── book/                       # mdbook documentation
│   ├── book.toml
│   ├── assets -> ../../build/book/assets
│   └── src/
│       ├── SUMMARY.md
│       └── *.md
├── changesets/                 # pending changelog entries
│   └── *.md
├── CHANGELOG.md                # rolled-up changelog
└── src/                        # Rust source code
```

## Build Tools

The `apollo-build-tools` crate provides CLI automation for:

- **Changeset management** - Create and manage changelog entries
- **PR validation** - Validate conventional commit titles, PR body, and changesets
- **Release automation** - Plan, start, RC, finish, and abort releases
- **Workspace introspection** - List crates, show dependencies

See `apollo-build-tools/book/` for detailed documentation.
