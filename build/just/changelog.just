# Changelog management recipes

# List pending changelog entries for a crate (interactive if not specified)
changelog-list crate="":
    cargo run -p apollo-build-tools -- changelog list {{ if crate != "" { crate } else { "" } }}

# Preview changelog rollup without making changes (interactive if not specified)
changelog-preview crate="" version="Unreleased":
    cargo run -p apollo-build-tools -- changelog preview {{ if crate != "" { crate } else { "" } }} --version {{version}}

# Roll up changelog files into CHANGELOG.md (dry-run, interactive if not specified)
changelog-rollup-dry version crate="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate != "" { crate } else { "" } }} --version {{version}} --dry-run

# Roll up changelog files into CHANGELOG.md (interactive if not specified)
changelog-rollup version crate="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate != "" { crate } else { "" } }} --version {{version}}

# Generate a changelog entry using AI (interactive if not specified)
changelog-generate crate="" filename="" base="origin/main":
    cargo run -p apollo-build-tools -- changelog generate {{ if crate != "" { crate } else { "" } }} --base {{base}} {{ if filename != "" { "--filename " + filename } else { "" } }}
