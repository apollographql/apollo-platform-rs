# Root justfile for apollo-platform-rs workspace

import "build/just/common.just"
import "build/just/setup.just"
import "build/just/changelog.just"
import "build/just/redis-test.just"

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

# Generate release plan (interactive if crate not specified)
release-plan crate="":
    cargo run -p apollo-build-tools -- release plan {{ if crate != "" { crate } else { "" } }}

# Generate release plan as JSON (interactive if crate not specified)
release-plan-json crate="":
    cargo run -p apollo-build-tools -- release plan {{ if crate != "" { crate } else { "" } }} --format json

# Start a release (creates release branch, CI creates final branch and PR)
release-start crate="":
    cargo run -p apollo-build-tools -- release start {{ if crate != "" { crate } else { "" } }}

# Start a release with a specific version
release-start-version crate version:
    cargo run -p apollo-build-tools -- release start {{crate}} --version={{version}}

# Create an RC release for testing
release-rc branch="":
    cargo run -p apollo-build-tools -- release rc {{ if branch != "" { branch } else { "" } }}

# Finish a release (trigger publish workflow after final PR is merged)
release-finish branch="":
    cargo run -p apollo-build-tools -- release finish {{ if branch != "" { branch } else { "" } }}

# Abort an in-progress release (deletes all associated branches)
release-abort branch="":
    cargo run -p apollo-build-tools -- release abort {{ if branch != "" { branch } else { "" } }}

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
