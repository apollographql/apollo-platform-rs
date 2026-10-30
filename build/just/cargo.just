# Cargo build, test, and check recipes

# Build the crate
build:
    cargo build --all-targets

# Build in release mode
build-release:
    cargo build --all-targets --release

# Run all tests
test:
    cargo test --all-targets
    cargo test --doc

# Run tests with output
test-verbose:
    cargo test --all-targets -- --nocapture
    cargo test --doc -- --nocapture

# Run tests with all features
test-all:
    cargo test --all-targets --all-features
    cargo test --doc --all-features

# Check code without building
check:
    cargo check --all-targets

# Run clippy linter
lint:
    cargo clippy --all-targets --all-features --workspace -- -D warnings

# Lint every feature in isolation, plus the empty feature set.
#
# `lint` only ever builds --all-features, which hides code whose imports are gated on a
# narrower feature list than the code using them. Such a mistake only breaks consumers who
# select features explicitly with default-features = false.
#
# Excluded until they lint cleanly with --no-default-features; drop each exclusion once fixed:
# - apollo-configuration: uses the `http` crate without enabling it
# - apollo-opentelemetry-stdout: `get_output` and `stdout_writer` are unused
# - apollo-redaction: tests import `SECRET_SCHEMA_KEY` without using it
[doc("Lint every feature in isolation, plus the empty feature set")]
lint-features:
    cargo hack clippy --each-feature --all-targets --workspace \
        --exclude apollo-configuration --exclude apollo-opentelemetry-stdout \
        --exclude apollo-redaction \
        -- -D warnings

# Format code
fmt:
    cargo fmt --all

# Check formatting
fmt-check:
    cargo fmt --all -- --check

# Build documentation
doc:
    cargo doc --no-deps --all-features

# Open documentation in browser
doc-open:
    cargo doc --no-deps --all-features --open

# Clean build artifacts
clean:
    cargo clean

# Update dependencies
update:
    cargo update

# Watch for changes and run tests
watch-test:
    cargo watch -x "test"

# Watch for changes and run clippy
watch-lint:
    cargo watch -x "clippy --all-targets"

# Run insta snapshot tests and review
insta-review:
    cargo insta test
    cargo insta review

# Accept all insta snapshots
insta-accept:
    cargo insta test --accept

# Check for circular dependencies
check-cycles:
    cargo ferris-wheel inspect --error-on-cycles --intra-workspace
