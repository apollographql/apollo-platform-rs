---
type: fix
description: build with no features or any single exporter feature
---

The crate now builds with `default-features = false`, with no features or with any single
exporter feature (`otlp`, `honeycomb`, `new-relic`, `grafana-cloud`, `datadog`,
`datadog-otlp`). Previously the always-compiled console exporter needed an import that was only
enabled by the exporter features.

This affects consumers who select features explicitly; the default set enables enough to hide it.
