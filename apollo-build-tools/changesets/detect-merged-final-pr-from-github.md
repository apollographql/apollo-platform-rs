---
type: fix
description: detect a merged prep PR from its state on GitHub, not its commit title
---

`release ci prep` now asks GitHub whether the prep branch's PR has merged, the same check `release ship` makes. Previously it searched the release branch for a commit titled `release: <primary> v<version>`, so a multi-crate prep PR that was merge-committed, or squashed as a single commit under its own commit title, went unnoticed and `ci prep` kept merging into the prep branch.
