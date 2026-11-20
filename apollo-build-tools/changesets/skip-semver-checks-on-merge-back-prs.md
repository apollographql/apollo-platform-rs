---
type: fix
description: merge-back PRs skip the breaking-change check on their title
---

`check pr --title` no longer runs `cargo-semver-checks` on a merge-back PR (`chore(reconcile): …`). A merge-back bumps the version of every crate in the release, so the check ran once per crate against the base branch, which could fill a CI runner's disk and fail Validate PR. The body and changeset checks already skipped merge-back PRs.
