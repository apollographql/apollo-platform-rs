---
type: fix
description: fix duplicating side-effect in `ctx.metrics()`
---

Calling `ctx.metrics()` previously added an extra copy of each metric on each subsequent call. Now it no longer creates such duplicates.
