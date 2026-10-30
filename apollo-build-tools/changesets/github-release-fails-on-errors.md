---
type: fix
description: fail `release ci github-release` when GitHub rejects a release
---

`release ci github-release` now exits non-zero and names every release GitHub failed to create, instead of reporting each failure as skipped and printing success. It still attempts the remaining releases first, and a release that already exists counts as done, so re-running the release workflow is safe.
