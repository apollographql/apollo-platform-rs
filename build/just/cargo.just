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
lint: demo::check-readme
    cargo clippy --all-targets --all-features --workspace -- -D warnings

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
