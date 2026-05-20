---
type: feat
description: add off-the-shelf classifiers for HealthReporterLayer
---

Adds a `classifiers` module with three ready-made classifiers for `HealthReporterLayer`:

- `classifiers::http_server_errors()` — marks unhealthy on any 5xx response; all other responses are healthy
- `classifiers::http_errors()` — marks unhealthy on any non-2xx response; all 2xx responses are healthy
- `classifiers::errors_only()` — always returns healthy, relying on the layer's built-in tower `Err` handling for unhealthy transitions

Unhealthy reasons are formatted as `"HTTP {status} {reason_phrase}"` (e.g. `"HTTP 503 Service Unavailable"`).
