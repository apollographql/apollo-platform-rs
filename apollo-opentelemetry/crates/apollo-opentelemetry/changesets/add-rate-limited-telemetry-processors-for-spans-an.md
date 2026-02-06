---
type: feat
description: add rate-limited telemetry processors for spans and logs
---

Introduces `RateLimitedSpanProcessor` and `RateLimitedLogProcessor` that wrap
existing OpenTelemetry processors to enforce configurable rate limits. This
provides cost protection against runaway telemetry from infinite loops or
unexpected load spikes.

Rate-limited items are dropped before entering the batch queue, and the
processors log periodic warnings (default: every 60s) to avoid log spam while
still alerting operators to the issue.