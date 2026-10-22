---
type: feat
description: log a WARN when an exporter fails to send spans or logs
---

When an exporter fails to send spans or log records, a WARN now names the exporter, its endpoint
and the error:

```
otlp_http span export failed (endpoint ****/v1/traces): <error reported by the exporter>
```

Until now a failed export showed up only in the `error.type` attribute of the
`otel.sdk.exporter.span.exported` and `otel.sdk.exporter.log.exported` metrics, so an unreachable
collector, a rejected API key and a TLS error all looked the same.

The logged endpoint shows only its path and the names of its query parameters. The scheme, host,
port, username, password, query values and fragment are replaced with `****`, so credentials in a
configured URL stay out of the log.

A failing exporter logs once per export attempt: once per batch behind a `batch` or `rate_limited`
processor, and once per span or log record behind a `simple` processor.

**New metric series:** exporters behind a `simple` processor, and the `console` exporter behind a
`batch` processor, now report the `otel.sdk.exporter.*` metrics like every other exporter.
Dashboards that aggregate these metrics will see series from those exporters for the first time.
