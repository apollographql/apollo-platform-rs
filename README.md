# Apollo Platform RS

Shared Rust libraries for Apollo products.

## Directory Structure

```
apollo-platform-rs/
├── tools/
│   ├── just/                   # Shared justfile recipes
│   │   ├── common.just         # Common build/test/lint recipes
│   │   └── setup.just          # Scaffolding recipes
│   ├── book/
│   │   └── assets/             # Shared mdbook assets (mermaid.css, mermaid.js)
│   └── release-planner/        # Release automation tool
├── apollo-errors-rs/           # Error handling library
└── justfile                    # Root workspace commands
```

## Crate Structure

Each crate follows this standard layout:

```
crate-name/
├── justfile                    # imports ../tools/just/common.just
├── book/                       # mdbook documentation
│   ├── book.toml
│   ├── assets -> ../../tools/book/assets
│   ├── src/
│   │   ├── SUMMARY.md
│   │   └── *.md
│   └── build/                  # generated (gitignored)
├── changelog/                  # pending changelog entries (optional)
│   └── *.md
├── CHANGELOG.md               # rolled-up changelog
└── src/                        # Rust source code
```

## Just Commands

Run `just --list` to see available commands. Common commands inherited by all crates:

| Command | Description |
|---------|-------------|
| `just build` | Build the crate |
| `just test` | Run all tests |
| `just lint` | Run clippy |
| `just fmt` | Format code |
| `just ci` | Run all CI checks |
| `just book` | Build mdbook documentation |
| `just book-serve` | Serve book with hot reload on port 3001 |
| `just changelog-list <crate>` | List pending changelog entries |
| `just changelog-rollup <crate> <version>` | Roll up changelog files |

From the workspace root, specify a crate path for book commands:

```sh
just book apollo-errors-rs
just book tools/release-planner
```

## Adding a New Crate

Use the scaffold command to create a new crate with the standard structure:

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
