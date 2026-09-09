---
type: fix
description: mark Redis connection URLs as secret in the generated JSON Schema
---

Redis connection URLs (both the single-server `url` and the cluster `urls` list) are now marked secret in the exported JSON Schema, and get their own schema definition rather than sharing the plain URL type's. A diagnostic for one of these fields no longer shows the raw value in its snippet.
