---
type: chore!
description: update opentelemetry dependencies to 0.33
---

Upgrades `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`,
`opentelemetry-http`, `opentelemetry-appender-log`,
`opentelemetry-appender-tracing` and `opentelemetry-semantic-conventions` to
0.33, and `opentelemetry-aws` to 0.21. `TelemetryBuilder` accepts and returns
OpenTelemetry SDK types, so applications must move their own `opentelemetry`
dependencies to 0.33 at the same time.

**Exporter behavior.** OTLP exporters built from configuration change as follows:

- Exports that fail with an error the OTLP specification marks as retryable
  (for HTTP: 429, 502, 503 and 504) are retried up to 3 times with exponential
  backoff and jitter.
- OTLP/HTTP request bodies over 64 MiB are dropped without being sent.
- OTLP/HTTP response bodies are read up to 4 MiB. A larger response fails the
  export.

**Exporters you build yourself.** If you build an `opentelemetry_otlp` exporter
and pass it to `TelemetryBuilder`, these upstream changes also apply:

- gRPC endpoints without a scheme, such as `collector:4317`, now use `https://`.
  Set `OTEL_EXPORTER_OTLP_INSECURE=true` or write the scheme explicitly to keep
  plaintext.
- An invalid OTLP endpoint environment variable makes building the exporter
  fail. Previously it fell back to another endpoint or to localhost. Empty
  endpoint variables are treated as unset.
- Use `.with_retry_policy(RetryPolicy::disabled())` to turn off retries.

See the [opentelemetry-otlp 0.33 changelog](https://github.com/open-telemetry/opentelemetry-rust/blob/opentelemetry-otlp-0.33.0/opentelemetry-otlp/CHANGELOG.md)
for the remaining API changes.
