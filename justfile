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

# Run semver checks for a crate
semver-check crate:
    cargo semver-checks --package {{crate}}

# Check if breaking changes are properly marked
check-breaking crate:
    cargo run -p apollo-build-tools -- release check-breaking {{crate}}

# Generate release plan (dry-run)
release-plan crate:
    cargo run -p apollo-build-tools -- release plan {{crate}}

# Generate release plan as JSON
release-plan-json crate:
    cargo run -p apollo-build-tools -- release plan {{crate}} --format json

# Execute release (local, for testing)
release crate:
    cargo run -p apollo-build-tools -- release execute {{crate}}

# Execute release dry-run
release-dry-run crate:
    cargo run -p apollo-build-tools -- release execute {{crate}} --dry-run

# List all workspace crates
list-crates:
    cargo run -p apollo-build-tools -- workspace list

# Show dependency graph
dep-graph:
    cargo run -p apollo-build-tools -- workspace graph

# Show crates that depend on a given crate
dependents crate:
    cargo run -p apollo-build-tools -- workspace graph {{crate}} --reverse

# Show dependencies of a crate
deps crate:
    cargo run -p apollo-build-tools -- workspace graph {{crate}}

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

# Run a specific crate's tests
test-crate crate:
    cargo test -p {{crate}}

# Build a specific crate
build-crate crate:
    cargo build -p {{crate}}

# Check a specific crate
check-crate crate:
    cargo check -p {{crate}}
