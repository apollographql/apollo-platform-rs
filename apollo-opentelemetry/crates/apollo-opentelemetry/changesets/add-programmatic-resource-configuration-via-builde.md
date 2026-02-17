---
type: feat
description: add programmatic resource configuration via builder API
---

Adds `with_resource_builder()` to `TelemetryBuilder` for configuring
OpenTelemetry resource attributes programmatically. This allows setting
service name, version, and custom attributes directly in code rather
than only through configuration files.

Attributes from the builder are merged with config file values, with
builder values taking precedence on conflicts. This lets you override
specific attributes (like `service.name`) while keeping other
config-defined attributes.