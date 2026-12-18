# APM Measuring

Datadog APM computes RED metrics (requests, errors, duration) for each service. A span
contributes to RED metrics when it carries `_dd.measured: 1`. Without this tag, only
top-level and service-entry spans are measured by default.

## How measuring is applied

The Datadog OTLP exporters set `_dd.measured` based on span kind:

| Span kind   | `_dd.measured` |
|-------------|----------------|
| `Internal`  | `0`            |
| Any other   | `1`            |

Every non-`Internal` span generates a hit in Datadog's RED metric aggregations, regardless
of where it sits in the trace tree. `Internal` spans — typically framework internals or
library spans not meaningful to end users — are excluded.

The tag is written on every span, so Datadog never falls back to its own default for it.

## Which exporters apply measuring

`datadog_otlp_http` and `datadog_otlp_grpc` add `_dd.measured` to every span they export. No
configuration is required.

## Overriding per span

Set `_dd.measured` on a span before it ends to override the default. An explicit value set by
instrumentation is kept:

```rust,ignore
// Opt out a non-Internal span from RED metrics.
span.set_attribute(KeyValue::new("_dd.measured", 0i64));

// Opt in an Internal span for RED metrics.
span.set_attribute(KeyValue::new("_dd.measured", 1i64));
```

Both `i64` and `bool` values are accepted; a `bool` is sent as `1` or `0`.
