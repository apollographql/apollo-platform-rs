# Changeset and changelog management recipes

# List pending changesets for a crate (interactive if not specified)
changeset-list crate="":
    cargo run -p apollo-build-tools -- changeset list {{ if crate != "" { crate } else { "" } }}

# Preview changelog (what it will look like after rollup)
changeset-preview crate="" version="Unreleased":
    cargo run -p apollo-build-tools -- changeset preview {{ if crate != "" { crate } else { "" } }} --version {{version}}
