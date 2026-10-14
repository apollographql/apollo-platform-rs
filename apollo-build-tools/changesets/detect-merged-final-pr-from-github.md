---
type: fix
description: detect a merged final PR from its state on GitHub, not its commit title
---

`release update` now asks GitHub whether the final branch's PR has merged, the same check `release finish` makes. Previously it searched the release branch for a commit titled `release: <primary> v<version>`, so a multi-crate final PR that was merge-committed, or squashed as a single commit under its own commit title, went unnoticed and `update` kept merging into the final branch.
