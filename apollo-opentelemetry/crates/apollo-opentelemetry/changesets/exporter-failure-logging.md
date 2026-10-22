---
type: feat
description: log a WARN when an exporter starts failing to send spans or logs
---

When an exporter starts failing to send spans or log records, a WARN now names the exporter, its
endpoint and the error:

```
otlp_http span export failed (endpoint ****/v1/traces): <error reported by the exporter>; further failures are counted in otel.sdk.exporter.span.exported until an export succeeds
```

Until now a failed export showed up only in the `error.type` attribute of the
`otel.sdk.exporter.span.exported` and `otel.sdk.exporter.log.exported` metrics, so an unreachable
collector, a rejected API key and a TLS error all looked the same.

The logged endpoint shows only its path and the names of its query parameters. The scheme, host,
port, username, password, query values and fragment are replaced with `****`, so credentials in a
configured URL stay out of the log.

An outage logs two lines, however many spans or batches fail during it: the WARN at the first
failure, and an INFO line such as `otlp_http span export recovered (endpoint ****/v1/traces)` at the
next successful export. The metrics still count every failure.

These lines use the `log` target `apollo_opentelemetry::export_failure` and reach the `log` logger
your application installs, such as `env_logger`. If you send `log` or `tracing` records into
OpenTelemetry with `with_log_bridge()` or `with_tracing_bridge()`, these lines are left out of it,
because a failing export pipeline can't reliably report its own failure. Watch the
`error.type` attribute of the export metrics instead.

**New metric series:** exporters behind a `simple` processor, and the `console` exporter behind a
`batch` processor, now report the `otel.sdk.exporter.*` metrics like every other exporter.
Dashboards that aggregate these metrics will see series from those exporters for the first time.
