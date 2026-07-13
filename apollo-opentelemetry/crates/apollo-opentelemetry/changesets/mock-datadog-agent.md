---
type: chore
description: add mock Datadog agent for integration tests
---

Adds `MockDatadogAgent` to the integration test utilities: an axum server
that decodes Datadog msgpack trace payloads, captures spans, and returns
configurable `rate_by_service` responses. Used by subsequent integration
tests for the native Datadog exporter, span naming, APM measuring, agent
sampling, and adaptive rate feedback.
