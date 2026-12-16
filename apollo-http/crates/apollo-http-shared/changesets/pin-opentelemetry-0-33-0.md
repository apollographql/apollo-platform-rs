---
type: fix
description: pin OpenTelemetry to 0.33.0 so trace IDs read from request headers are kept
---

`opentelemetry_sdk` 0.33.1 gives a span a new random trace ID when its parent has a trace ID but
no span ID, which is what a propagator builds from a trace ID in a request header. This release
requires `opentelemetry` and `opentelemetry_sdk` `=0.33.0`, so your application must use 0.33.0
as well. The pin will be relaxed once an OpenTelemetry release includes the upstream fix
([open-telemetry/opentelemetry-rust#3789](https://github.com/open-telemetry/opentelemetry-rust/issues/3789)).
