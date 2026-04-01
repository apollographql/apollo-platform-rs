---
type: feat
description: add `experimental-code-location` feature flag for code location attributes on log records
---

Enable the `experimental-code-location` feature to include the source file, line number, and module path on log records:

```toml
apollo-opentelemetry = { version = "...", features = ["experimental-code-location"] }
```

When enabled, log records emitted via `log::` or `tracing::` macros will carry code location attributes, which appear in the pretty-printed stdout exporter as a `module::path` before the message and a `file.rs:line` suffix.

This feature is opt-in because it relies on `experimental_metadata_attributes` in the upstream `opentelemetry-appender-log` and `opentelemetry-appender-tracing` crates, which the OpenTelemetry project considers experimental and may change in a future release.

`TelemetryContext` (from `apollo-opentelemetry-test`) now captures `tracing::` log events in addition to `log::` events, making it easier to assert on logs emitted via either crate.