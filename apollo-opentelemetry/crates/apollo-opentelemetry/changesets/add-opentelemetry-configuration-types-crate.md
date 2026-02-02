---
type: feat
description: add OpenTelemetry configuration types crate
---

Adds the `apollo-opentelemetry` crate, initially providing typed configuration for
OpenTelemetry, following the OTel declarative configuration standard.

Includes configuration types for:
- Tracer, meter, and logger providers with batch/simple processors
- OTLP HTTP/gRPC exporters with full TLS and compression support
- First-class APM vendor presets: Datadog, New Relic, Honeycomb, Grafana Cloud
- Sampling strategies (always on/off, ratio-based, parent-based)
- Resource attributes, propagators, and attribute limits
- Metric views and aggregation configuration