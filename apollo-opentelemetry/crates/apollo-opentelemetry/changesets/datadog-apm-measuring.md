---
type: feat
description: add Datadog APM measuring processor
---

`DatadogMeasuredProcessor` sets `_dd.measured` based on span kind: `1` for all
non-`Internal` spans; `0` for `Internal` spans. The Datadog agent reads this to decide
which spans generate RED metrics (requests, errors, duration).

Set `_dd.measured: 1` or `_dd.measured: 0` on a span before it ends to override the
default. The processor preserves an explicit attribute set by instrumentation.

Active on all Datadog exporter paths — `datadog_agent`, `datadog_agent_otlp`, `datadog_otlp`,
and `datadog_otlp_grpc` — across simple, batch, and rate-limited processor types.

On the native msgpack path the flag is also encoded in the W3C `tracestate` header. On OTLP
paths it is set as a span attribute.
