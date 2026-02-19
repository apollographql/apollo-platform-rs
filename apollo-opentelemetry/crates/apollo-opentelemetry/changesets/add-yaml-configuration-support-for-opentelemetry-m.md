---
type: feat
description: add YAML configuration support for OpenTelemetry metric views
---

Metric views can now be configured via YAML to customize how metrics are
aggregated and exported. Views allow you to:

- Drop unwanted metrics by name pattern (e.g., `internal.*`)
- Rename metrics and update descriptions
- Customize histogram bucket boundaries
- Filter which attributes are included in metric streams
- Set cardinality limits per metric