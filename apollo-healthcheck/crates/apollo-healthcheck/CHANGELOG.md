# Changelog

All notable changes to **apollo-healthcheck** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.0]

### 🐛 Bug Fixes

#### readiness recovery starts at the report and follows Tokio time ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

The recovery window now starts when `report_unhealthy` is called. It used to start at the next
readiness check, so an indicator could recover up to one probe interval late. If the window has
already ended by the next check, that check answers ready, and the unhealthy and recovered
transitions and logs are still recorded.

Recovery measures `recovery_ttl` with `tokio::time::Instant`, so a test can pause and advance Tokio
time to make an indicator recover. Pausing time needs Tokio's `test-util` feature in your
dev-dependencies.



## [0.5.2]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.3.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate is now licensed under MIT instead of the Elastic License 2.0.



## [0.1.1]

### ✨ Features

#### introduce apollo-healthcheck ([#408](https://github.com/apollographql/apollo-platform-rs/pull/408), [#409](https://github.com/apollographql/apollo-platform-rs/pull/409), [#410](https://github.com/apollographql/apollo-platform-rs/pull/410), [#420](https://github.com/apollographql/apollo-platform-rs/pull/420), [#422](https://github.com/apollographql/apollo-platform-rs/pull/422), [#423](https://github.com/apollographql/apollo-platform-rs/pull/423), [#425](https://github.com/apollographql/apollo-platform-rs/pull/425)) by @DMallare

`apollo-healthcheck` provides liveness, readiness, and startup probe endpoints as a tower service with YAML configuration and OTel observability.

Register indicators with the builder and serve the three probe endpoints:

```rust
let service = HealthEndpoints::builder(config)
    .readiness(readiness_signal)
    .liveness(liveness_signal)
    .startup(startup_latch)
    .build()
    .into_service();
```

Drive indicator state directly via write handles (`ReadinessSignal`, `LivenessSignal`, `StartupLatch`), or automatically from response traffic using `HealthReporterLayer` with a `HealthClassifier`. Built-in classifiers cover the common cases: `classifiers::http_server_errors()` marks unhealthy on any 5xx; `classifiers::errors_only()` relies on tower `Err` responses only.

Probe responses are JSON listing each indicator's state (`"healthy"`, `"unhealthy"`, or `"pending"` for startup), with a reason and timestamp for unhealthy indicators. Endpoints return 503 when any indicator is unhealthy, 200 otherwise.

Configure probe paths and `recovery_ttl` (how long a readiness indicator stays unhealthy before auto-recovering) via a `healthcheck:` YAML block. All fields support `${env.VAR_NAME}` substitution.

OTel metrics emitted:

- `apollo.health.indicator.transitions` — incremented on every state change with `from`/`to` attributes
- `apollo.health.indicator.states` — `1` while an indicator is in the named state, `0` otherwise
- `apollo.health.probe.requests` — incremented per probe request with type and status code

Structured logs: `WARN` on unhealthy transitions, `INFO` on recovery and startup latch fire.
