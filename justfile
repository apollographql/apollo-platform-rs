# Root justfile for apollo-platform-rs workspace

import "build/just/common.just"
import "build/just/setup.just"
import "build/just/changelog.just"

# List available recipes
default:
    @just --list

# ============================================
# Release Management
# ============================================

# Validate commits follow conventional format
lint-commits base="origin/main":
    cargo run -p apollo-build-tools -- validate commits --base {{base}}

# Run semver checks for a crate (interactive if not specified)
semver-check crate="":
    cargo semver-checks --package {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- workspace select` } }}

# Check if breaking changes are properly marked (interactive if not specified)
check-breaking crate="":
    cargo run -p apollo-build-tools -- release check-breaking {{ if crate != "" { crate } else { "" } }}

# Generate release plan (interactive if crate not specified)
release-plan crate="":
    cargo run -p apollo-build-tools -- release plan {{ if crate != "" { crate } else { "" } }}

# Generate release plan as JSON (interactive if crate not specified)
release-plan-json crate="":
    cargo run -p apollo-build-tools -- release plan {{ if crate != "" { crate } else { "" } }} --format json

# Execute release (interactive if crate not specified)
release crate="":
    cargo run -p apollo-build-tools -- release execute {{ if crate != "" { crate } else { "" } }}

# Execute release dry-run (interactive if crate not specified)
release-dry-run crate="":
    cargo run -p apollo-build-tools -- release execute {{ if crate != "" { crate } else { "" } }} --dry-run

# List all workspace crates
list-crates:
    cargo run -p apollo-build-tools -- workspace list

# Show dependency graph
dep-graph:
    cargo run -p apollo-build-tools -- workspace graph

# Show crates that depend on a given crate (interactive if not specified)
dependents crate="":
    cargo run -p apollo-build-tools -- workspace graph {{ if crate != "" { crate } else { "" } }} --reverse

# Show dependencies of a crate (interactive if not specified)
deps crate="":
    cargo run -p apollo-build-tools -- workspace graph {{ if crate != "" { crate } else { "" } }}

# Create a PR with AI-generated conventional commit title
pr base="main" crate="":
    cargo run -p apollo-build-tools -- pr create --base {{base}} {{ if crate != "" { "--crate-path " + crate } else { "" } }}

# Create a draft PR with AI-generated conventional commit title
pr-draft base="main" crate="":
    cargo run -p apollo-build-tools -- pr create --base {{base}} --draft {{ if crate != "" { "--crate-path " + crate } else { "" } }}

# Validate PR title (for CI)
pr-validate-title pr="" crate="":
    cargo run -p apollo-build-tools -- pr validate title {{ if pr != "" { pr } else { "" } }} {{ if crate != "" { "--crate-path " + crate } else { "" } }}

# Validate PR body (for CI)
pr-validate-body pr="":
    cargo run -p apollo-build-tools -- pr validate body {{ if pr != "" { pr } else { "" } }}

# ============================================
# Workspace Helpers
# ============================================

# Run a specific crate's tests (interactive if not specified)
test-crate crate="":
    cargo test -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- workspace select` } }}

# Build a specific crate (interactive if not specified)
build-crate crate="":
    cargo build -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- workspace select` } }}

# Check a specific crate (interactive if not specified)
check-crate crate="":
    cargo check -p {{ if crate != "" { crate } else { `cargo run -q -p apollo-build-tools -- workspace select` } }}
