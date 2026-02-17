---
type: feat!
description: add HTTP context propagation middleware for tower services
---

Adds tower middleware for OpenTelemetry trace context propagation in HTTP
requests. New `http_server_propagation()` and `http_client_propagation()`
methods on `ServiceBuilderExt` allow extracting trace context from incoming
requests and injecting it into outgoing requests.

Also adds `Telemetry::propagator()` to get a configured composite propagator,
and exposes `PropagatorConfig` and `Propagator` types publicly.

**Breaking change:** `ServiceBuilderExt` trait has two new required methods.
Downstream implementations of this trait must add `http_server_propagation()`
and `http_client_propagation()` methods.