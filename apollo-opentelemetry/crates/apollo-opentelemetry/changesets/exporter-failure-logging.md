---
type: feat
description: log span and log export failures at WARN
---

Failed exports now emit a WARN naming the exporter, its endpoint, and the
underlying error, in this form:

```
otlp_http span export failed (endpoint http://collector:4318/): <cause reported by the exporter>
```

Export failures were previously visible only through the
`otel.sdk.exporter.{span,log}.exported` counter's `error.type` attribute, which
records that a failure happened but not why. An unreachable agent, a rejected API
key, or a TLS failure produced no log line, so the endpoint and cause had to be
inferred.

The endpoint is logged without any username, password, query string or fragment,
so credentials embedded in the configured URL stay out of the log.

This applies to every configured exporter. A failing exporter logs once per export
attempt: once per batch for `batch` and `rate_limited` processors, and once per
span or log record for `simple` processors.

Exporters behind `simple` processors, and the `console` exporter behind `batch`
processors, previously reported no `otel.sdk.exporter.*` metrics at all. They now
report the same metrics as every other exporter.
