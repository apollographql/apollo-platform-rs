---
type: fix
description: fail non-interactive `release finish` when the final PR is not merged
---

Run without a terminal, `release finish` now exits non-zero with a message saying the final PR isn't merged, instead of exiting successfully without triggering the publish workflow.
