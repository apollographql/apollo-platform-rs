# Apollo Platform RS

Shared Rust libraries for Apollo products.

## Using These Libraries

Libraries are available on [crates.io](https://crates.io).

| Crate | Description |
|-------|-------------|
| [`apollo-configuration`](https://crates.io/crates/apollo-configuration) | Typed YAML configuration loading |
| [`apollo-errors`](https://crates.io/crates/apollo-errors) | Structured error types with HTTP status mapping |
| [`apollo-redaction`](https://crates.io/crates/apollo-redaction) | Sensitive-data wrapping that redacts on display and serialisation |
| [`apollo-http-client`](https://crates.io/crates/apollo-http-client) | Tower HTTP client over TCP and Unix sockets |
| [`apollo-http-server-telemetry`](https://crates.io/crates/apollo-http-server-telemetry) | HTTP server instrumentation following OpenTelemetry semantic conventions |
| [`apollo-http-cache-control`](https://crates.io/crates/apollo-http-cache-control) | `Cache-Control` parsing, and combining across upstream responses |
| [`apollo-opentelemetry`](https://crates.io/crates/apollo-opentelemetry) | Standard OpenTelemetry configuration |
| [`apollo-opentelemetry-stdout`](https://crates.io/crates/apollo-opentelemetry-stdout) | Stdout exporters for OpenTelemetry |
| [`apollo-cors`](https://crates.io/crates/apollo-cors) | CORS middleware |
| [`apollo-qos`](https://crates.io/crates/apollo-qos) | Quality-of-service layers |
| [`apollo-service-pool`](https://crates.io/crates/apollo-service-pool) | Tower layer that lends each request an idle instance of a service instead of cloning it per request |

[`apollo-platform-demo`](./apollo-platform-demo) is a complete working example — an MCP gateway with JWT authorisation, CORS, and OpenTelemetry instrumentation — showing how these libraries fit together in a real service.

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

See [DEVELOPMENT.md](./DEVELOPMENT.md) for commit, changeset, and PR
authoring guidance.

```sh
# Validate PR title, body, and changesets locally
just pr-check

# Preview what the changelog will look like after rollup
just changeset-preview
```

### Release Workflow

```sh
# Preview what will be released and at what version
just release-plan apollo-errors

# Start the release — CI creates the prep branch and PR
just release-start apollo-errors

# Optional: cut an RC for external testing (publishes to private registry)
just release-rc
```

Merge the prep PR on GitHub, then trigger publish:

```sh
just release-ship
```

CI tags the release, publishes to crates.io, and opens a merge-back PR. Merge the merge-back PR to bring version bumps and the curated changelog back to main.

See [RELEASING.md](./RELEASING.md) for the full process: cherry-picks, changelog curation, and multi-crate coordinated releases.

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
| `just changeset-list [crate]` | List pending changesets |
| `just changeset-preview [crate]` | Preview changelog after rollup |

### PR Management

| Command | Description |
|---------|-------------|
| `just pr-check [number]` | Validate PR title, body, and changesets |

### Release Management

| Command | Description |
|---------|-------------|
| `just release-plan [crate]` | Preview release plan |
| `just release-start [crate]` | Start a release |
| `just release-rc [branch]` | Create an RC release |
| `just release-ship [branch]` | Ship a release |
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
- **Release automation** - Plan, start, RC, ship and abort releases
- **Workspace introspection** - List crates, show dependencies

See `apollo-build-tools/book/` for detailed documentation.
