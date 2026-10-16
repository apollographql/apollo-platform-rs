---
type: fix
description: fail non-interactive `release ship` when the prep PR is not merged
---

Run without a terminal, `release ship` now exits non-zero with a message saying the prep PR isn't merged, instead of exiting successfully without triggering the ship workflow.
