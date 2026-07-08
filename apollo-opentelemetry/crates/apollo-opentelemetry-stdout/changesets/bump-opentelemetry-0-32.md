---
type: chore
description: bump opentelemetry dependencies to 0.32 and trim default features
---

Upgrades `opentelemetry`, `opentelemetry_sdk`, and `opentelemetry-proto` to their
latest releases and disables default features on the crates that don't need them.
`opentelemetry-proto` now comes from the workspace dependency instead of being
pinned locally.