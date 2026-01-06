# Common recipes shared across all Apollo crates
# Import this in your justfile with: import "../build/just/common.just"

import "cargo.just"
import "book.just"

# Run all CI checks locally
ci: fmt-check lint check-cycles test-all doc
