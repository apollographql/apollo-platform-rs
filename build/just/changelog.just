# Changeset and changelog management recipes

# Generate a changeset file using AI (interactive if not specified)
changeset-generate crate="" filename="" base="origin/main":
    cargo run -p apollo-build-tools -- changeset generate {{ if crate != "" { crate } else { "" } }} --base {{base}} {{ if filename != "" { "--filename " + filename } else { "" } }}

# List pending changesets for a crate (interactive if not specified)
changeset-list crate="":
    cargo run -p apollo-build-tools -- changeset list {{ if crate != "" { crate } else { "" } }}

# Preview changelog (what it will look like after rollup)
changelog-preview crate="" version="Unreleased":
    cargo run -p apollo-build-tools -- changelog preview {{ if crate != "" { crate } else { "" } }} --version {{version}}

# Roll up changesets into CHANGELOG.md (dry-run, interactive if not specified)
changelog-rollup-dry version crate="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate != "" { crate } else { "" } }} --version {{version}} --dry-run

# Roll up changesets into CHANGELOG.md (interactive if not specified)
changelog-rollup version crate="":
    cargo run -p apollo-build-tools -- changelog rollup {{ if crate != "" { crate } else { "" } }} --version {{version}}
