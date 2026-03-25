---
type: feat
description: add cardinality_limits to metric readers
---

Metric readers now support `cardinality_limits`, which controls the maximum number of distinct attribute value combinations tracked per instrument. Configurable per instrument kind (`counter`, `gauge`, `histogram`, `observable_counter`, `observable_gauge`, `observable_up_down_counter`, `up_down_counter`) with a `default` fallback of 2000 (the SDK default).

**Known limitations:** The Rust OTel SDK applies views globally rather than per-reader, so multiple readers with different cardinality limits will not behave as expected. Additionally, user-defined views that match an instrument take priority and will not inherit these limits. Both limitations are tracked at https://github.com/open-telemetry/opentelemetry-rust/issues/3437.
