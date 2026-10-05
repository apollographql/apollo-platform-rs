---
type: chore!
description: update opentelemetry dependencies to 0.33
---

Upgrades `opentelemetry` and `opentelemetry-semantic-conventions` to 0.33.
Header attributes and body telemetry take and return `opentelemetry` 0.33 types
such as `KeyValue` and `Context`, so callers must use `opentelemetry` 0.33 as
well.
