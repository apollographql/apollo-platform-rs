# Changelog management recipes

# Generate changelog for a crate (from git commits)
changelog crate version="":
    cargo run -p apollo-build-tools -- changelog generate {{crate}} {{ if version != "" { "--version " + version } else { "" } }}

# List pending changelog entries for a crate
changelog-list crate_path:
    cargo run -p apollo-build-tools -- changelog list {{crate_path}}

# Preview changelog rollup without making changes
changelog-preview crate_path version="Unreleased":
    cargo run -p apollo-build-tools -- changelog preview {{crate_path}} --version {{version}}

# Roll up changelog files into CHANGELOG.md (dry-run)
changelog-rollup-dry crate_path version:
    cargo run -p apollo-build-tools -- changelog rollup {{crate_path}} --version {{version}} --dry-run

# Roll up changelog files into CHANGELOG.md
changelog-rollup crate_path version:
    cargo run -p apollo-build-tools -- changelog rollup {{crate_path}} --version {{version}}

# Generate a changelog entry using AI (claude or codex)
changelog-generate crate_path filename="" base="origin/main":
    cargo run -p apollo-build-tools -- changelog generate {{crate_path}} --base {{base}} {{ if filename != "" { "--filename " + filename } else { "" } }}
