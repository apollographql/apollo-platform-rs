---
type: fix
description: exempt only the dependency bot's manifest-only PRs from changesets, and semver-check affected crates for non-crate scopes
---

`check pr --changesets` no longer skips the changeset check because a title contains `chore(deps)` or `fix(deps)`. It skips it only when the PR author matches the `[actors.dependency-bot]` login in `.build-tools/config.toml`, the PR changes nothing but `Cargo.toml`, `Cargo.lock` or `.github/workflows/` files, and the title isn't marked breaking.

When the title's scope isn't a workspace crate, `check pr --title` now runs `cargo-semver-checks` on every crate the PR changed, plus every crate that inherits (`workspace = true`) a `[workspace.dependencies]` entry the PR added, removed or changed in the root `Cargo.toml`. So a `chore(deps)!` workspace dependency bump must match a real breaking API change, and a `fix(deps)` bump fails when it breaks one. A breaking title also needs a changeset for each of those inheriting crates. A non-crate scope that changes no crate no longer raises the "Cannot verify breaking flag" warning.
