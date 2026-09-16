---
type: feat!
description: remove `changeset new` and `pr create` subcommands
---

The AI-assisted `apollo-build-tools changeset new` and
`apollo-build-tools pr create` subcommands have been removed. Authoring
changesets and opening pull requests is now done by hand — see
`DEVELOPMENT.md` in the workspace root for the recommended workflow.

The corresponding `just changeset-new`, `just pr`, and `just pr-draft`
recipes have also been removed. The `apollo-build-tools changeset {list,
preview, rollup}` and `apollo-build-tools check pr` commands are unchanged.

**Migration:**

- Replace `just changeset-new` / `apollo-build-tools changeset new` with
  authoring the changeset file directly under `<crate>/changesets/`.
- Replace `just pr` / `apollo-build-tools pr create` with
  `gh pr create` (or the GitHub web UI).
