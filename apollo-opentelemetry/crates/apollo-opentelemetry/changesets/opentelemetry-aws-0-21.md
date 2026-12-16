---
type: fix
description: depend on opentelemetry-aws 0.21 so applications can use OpenTelemetry 0.33.0
---

`opentelemetry-aws` 0.22 requires OpenTelemetry 0.33.1, which loses trace IDs read from
request headers (see the pin to 0.33.0 in this release). The X-Ray propagator behaves the same on
0.21.
