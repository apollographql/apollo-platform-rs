# Changelog management recipes

# Generate changelog for a crate (interactive if not specified)
changelog crate="" version="":
    cargo run -p apollo-build-tools -- changelog generate {{ if crate != "" { crate } else { "" } }} {{ if version != "" { "--version " + version } else { "" } }}

# List pending changelog entries for a crate (interactive if not specified)
changelog-list crate_path="":
    cargo run -p apollo-build-tools -- changelog list {{ if crate_path != "" { crate_path } else { `cargo run -q -p apollo-build-tools -- workspace select-path` } }}

# Preview changelog rollup without making changes (interactive if not specified)
changelog-preview crate_path="" version="Unreleased":
    cargo run -p apollo-build-tools -- changelog preview {{ if crate_path != "" { crate_path } else { `cargo run -q -p apollo-build-tools -- workspace select-path` } }} --version {{version}}

# Roll up changelog files into CHANGELOG.md (dry-run, interactive if not specified)
changelog-rollup-dry version crate_path="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate_path != "" { crate_path } else { `cargo run -q -p apollo-build-tools -- workspace select-path` } }} --version {{version}} --dry-run

# Roll up changelog files into CHANGELOG.md (interactive if not specified)
changelog-rollup version crate_path="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate_path != "" { crate_path } else { `cargo run -q -p apollo-build-tools -- workspace select-path` } }} --version {{version}}

# Generate a changelog entry using AI (interactive if not specified)
changelog-generate crate_path="" filename="" base="origin/main":
    cargo run -p apollo-build-tools -- changelog generate {{ if crate_path != "" { crate_path } else { "" } }} --base {{base}} {{ if filename != "" { "--filename " + filename } else { "" } }}
