---
type: fix
description: fetch all release tags before planning releases
---

Explicitly fetch all tags from origin so release planning can recognize published
changes even when their release tags are not automatically fetched with branches.
