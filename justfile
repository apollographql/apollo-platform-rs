# Root justfile for apollo-platform-rs workspace

import "build/just/common.just"
import "build/just/setup.just"
import "build/just/changelog.just"

mod demo "apollo-platform-demo/justfile"

# List available recipes
default:
    @just --list

# ============================================
# Release Management
# ============================================

# Validate commits follow conventional format
lint-commits base="origin/main":
    cargo run -p apollo-build-tools -- check commits --base {{base}}

# Run semver checks for a crate (interactive if not specified)
semver-check crate="" baseline="origin/main":
    cargo semver-checks --package {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }} --baseline-rev {{baseline}}

# Preview a release plan: just release-plan [CRATE] [OPTIONS]
release-plan *args:
    cargo run -p apollo-build-tools -- release plan {{args}}

# Start a release: just release-start [CRATE] [OPTIONS]
release-start *args:
    cargo run -p apollo-build-tools -- release start {{args}}

# Cut the next RC of a release: just release-rc [BRANCH] [OPTIONS]
release-rc *args:
    cargo run -p apollo-build-tools -- release rc {{args}}

# Ship a release once its prep PR has merged: just release-ship [BRANCH] [OPTIONS]
release-ship *args:
    cargo run -p apollo-build-tools -- release ship {{args}}

# Abort a release in progress: just release-abort [BRANCH] [OPTIONS]
release-abort *args:
    cargo run -p apollo-build-tools -- release abort {{args}}

# List all workspace crates
list-crates:
    cargo run -p apollo-build-tools -- info crates

# Show dependency graph
dep-graph:
    cargo run -p apollo-build-tools -- info deps

# Show crates that depend on a given crate (interactive if not specified)
dependents crate="":
    cargo run -p apollo-build-tools -- info deps {{ if crate != "" { crate } else { "" } }} --reverse

# Show dependencies of a crate (interactive if not specified)
deps crate="":
    cargo run -p apollo-build-tools -- info deps {{ if crate != "" { crate } else { "" } }}

# Validate publishable crates carry the expected LICENSE
license-check:
    cargo run -p apollo-build-tools -- check licenses

# Validate no workspace crate depends on itself
self-dependency-check:
    cargo run -p apollo-build-tools -- check self-dependencies

# Validate PR (title, body, changesets)
pr-check pr="" crate="":
    cargo run -p apollo-build-tools -- check pr {{ if pr != "" { pr } else { "" } }} {{ if crate != "" { "--crate-path " + crate } else { "" } }}

# ============================================
# Workspace Helpers
# ============================================

# Run a specific crate's tests (interactive if not specified)
test-crate crate="":
    cargo test -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }}

# Build a specific crate (interactive if not specified)
build-crate crate="":
    cargo build -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }}

# Check a specific crate (interactive if not specified)
check-crate crate="":
    cargo check -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }}

# Run test coverage for a specific crate (interactive if not specified)
coverage crate="":
    cargo llvm-cov --package {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }} --show-missing-lines

# Run test coverage and open HTML report (interactive if not specified)
coverage-html crate="":
    cargo llvm-cov --package {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- info select` } }} --html --open

# Run cargo clean in all worktrees under .worktrees/
clean-worktrees:
    #!/usr/bin/env bash
    set -euo pipefail
    for worktree in .worktrees/*/; do
        if [ -f "${worktree}Cargo.toml" ]; then
            echo "Cleaning ${worktree}..."
            cargo clean --manifest-path "${worktree}Cargo.toml"
        fi
    done
