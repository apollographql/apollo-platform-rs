---
type: feat
description: add Datadog adaptive rate feedback
---

When `agent_sampling.rate_feedback: true`, the native Datadog exporter now
reads the `rate_by_service` map from each agent flush response and uses
those per-service rates to drive sampling decisions on fresh traces.

Rates expire 60 seconds after the last successful response; when the table
is empty or stale the configured base sampler is used as a fallback. On a
malformed response, existing rates are retained and a warning is logged.
