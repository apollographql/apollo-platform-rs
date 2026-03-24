---
type: feat
description: add temporality_preference, default_histogram_aggregation, headers_list, and cardinality_limits to OTLP exporter config
---

OTLP HTTP and gRPC exporters now support four new configuration fields:

- `temporality_preference` — controls whether metrics are exported as `cumulative`, `delta`, or `low_memory` temporality. Defaults to `cumulative` per the OTLP specification.
- `default_histogram_aggregation` — selects between `explicit_bucket_histogram` (default) and `base2_exponential_bucket_histogram` for histogram instruments.
- `headers_list` — accepts headers as a comma-separated `name=value` string with percent-encoded values, merged after the structured `headers` list.
- `cardinality_limits` — per-instrument-type limits on the number of distinct attribute combinations tracked by a metric reader. Configurable per instrument kind (`counter`, `histogram`, etc.) with a `default` fallback (2000).