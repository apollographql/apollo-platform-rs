# Changelog

All notable changes to **apollo-healthcheck** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### emit OTel metrics and structured logs for indicator state transitions and probe requests ([#425](https://github.com/apollographql/apollo-platform-rs/pull/425)) by @DMallare

Adds observability signals for health indicator state transitions and probe requests.

Counters added:

- `apollo.health.indicator.transitions` — incremented on every state change, with `apollo.health.indicator.name`, `apollo.health.indicator.type`, `apollo.health.indicator.state.from`, and `apollo.health.indicator.state.to` attributes
- `apollo.health.probe.requests` — incremented per probe request with attributes `apollo.health.probe.type` and `http.response.status_code`

UpDownCounter added:

- `apollo.health.indicator.states` — `1` while an indicator is in the named state, `0` otherwise; the `apollo.health.indicator.state` attribute carries the state name (`unhealthy`, `pending`)

Logs added:

- A `WARN` log (`"indicator unhealthy"`) is emitted on unhealthy transitions, with fields `apollo.health.indicator.name`, `apollo.health.indicator.type`, and `apollo.health.indicator.reason`
- An `INFO` log (`"indicator recovered"`) is emitted on recovery, with fields `apollo.health.indicator.name`, `apollo.health.indicator.type`, and `apollo.health.indicator.recovery_method` (`ttl` or `explicit`)
- An `INFO` log (`"startup latch fired"`) is emitted when a startup latch fires, with fields `apollo.health.indicator.name`, `apollo.health.indicator.type`, and `apollo.health.indicator.recovery_method` (`explicit`)

#### add off-the-shelf classifiers for HealthReporterLayer ([#423](https://github.com/apollographql/apollo-platform-rs/pull/423)) by @DMallare

Adds a `classifiers` module with two ready-made classifiers for `HealthReporterLayer`:

- `classifiers::http_server_errors()` — marks unhealthy on any 5xx response
- `classifiers::errors_only()` — always returns healthy, relying on the layer's built-in tower `Err` handling for unhealthy transitions

Unhealthy reasons are formatted as `"HTTP {status} {reason_phrase}"` (e.g. `"HTTP 503 Service Unavailable"`).

#### add HealthReporterLayer tower middleware ([#422](https://github.com/apollographql/apollo-platform-rs/pull/422)) by @DMallare

Introduces `HealthReporterLayer`, `HealthClassifier`, and `HealthClassification` — a tower middleware that automatically drives a `ReadinessSignal` from observed response traffic.

Wrap any inner service with `HealthReporterLayer::new(signal, classifier)`. When the classifier returns `Unhealthy(reason)`, the signal is marked unhealthy using the reason's `Display` representation. Inner service errors are always treated as unhealthy regardless of the classifier. TTL-based auto-recovery handles the transition back to healthy.

#### probe endpoints return a structured JSON body ([#420](https://github.com/apollographql/apollo-platform-rs/pull/420)) by @DMallare

Probe endpoints now respond with a JSON body that names each indicator and reports its state as `"healthy"` or `"unhealthy"`. Unhealthy indicators include the reason and the time they turned unhealthy. The startup latch is reported as `"pending"` until it turns healthy. Endpoints return status code 503 when any indicator is unhealthy, 200 otherwise.

#### add HealthEndpoints builder and tower probe service ([#410](https://github.com/apollographql/apollo-platform-rs/pull/410)) by @DMallare

Introduces `HealthEndpoints`, `HealthEndpointsBuilder`, and `HealthService`.

Build with `HealthEndpoints::builder(config)`, register indicators with `.liveness()`, `.readiness()`, and `.startup()`, then call `.into_service()` to get a `tower::Service` that handles the three probe endpoints:

```rust
let service = HealthEndpoints::builder(config)
    .readiness(bp_indicator)
    .liveness(lv_indicator)
    .startup(st_indicator)
    .build()
    .into_service();
```

#### add ReadinessSignal, LivenessSignal, and StartupLatch write handles ([#409](https://github.com/apollographql/apollo-platform-rs/pull/409)) by @DMallare

Introduces the public write-handle API for driving health indicator state.

#### add HealthEndpointsConfig for YAML-driven probe configuration ([#408](https://github.com/apollographql/apollo-platform-rs/pull/408)) by @DMallare

Services can now configure the health probe service via a `healthcheck:` YAML block.
`HealthEndpointsConfig` exposes a `recovery_ttl` (how long a readiness indicator stays
unhealthy before auto-recovering; human-readable, e.g. `30s`) and a `paths` section
that controls the URL paths served by the three probe endpoints. All fields have
sensible defaults and support `${env.VAR_NAME}` substitution.


### 🐛 Bug Fixes

#### wire recovery_ttl config to readiness indicators in the builder ([#435](https://github.com/apollographql/apollo-platform-rs/pull/435)) by @DMallare

`HealthEndpointsConfig::recovery_ttl` was parsed from config but never applied to
readiness indicators. Indicators now auto-recover after the configured duration.


