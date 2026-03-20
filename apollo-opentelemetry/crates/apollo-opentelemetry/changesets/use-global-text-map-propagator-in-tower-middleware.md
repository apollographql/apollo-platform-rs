---
type: feat!
description: use global text map propagator in tower middleware
---

`http_server_propagation()` and `http_client_propagation()` on `ServiceBuilderExt` no longer accept a propagator argument. They now use the globally registered text map propagator instead.

`Telemetry::propagator()` has been removed. Use `opentelemetry::global::get_text_map_propagator` directly if you need manual context extraction or injection.

Migration: Register your propagator globally (e.g. via `TelemetryBuilder::with_global_propagator()`) and remove the propagator argument from `http_server_propagation()` and `http_client_propagation()` call sites.