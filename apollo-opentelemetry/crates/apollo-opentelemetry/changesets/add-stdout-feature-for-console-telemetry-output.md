---
type: feat
description: add stdout feature for console telemetry output
---

Adds a new `stdout` feature flag that enables console-based telemetry exporters
for traces, metrics, and logs. When enabled, the `Console` exporter variant
becomes available in configuration, outputting telemetry data to stdout in
either JSON, pretty-printed text, or auto-detected format.