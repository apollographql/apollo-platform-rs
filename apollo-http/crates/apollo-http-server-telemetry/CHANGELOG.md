# Changelog

All notable changes to **apollo-http-server-telemetry** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.2]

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

#### add HTTP server telemetry tower layer following OTel semantic conventions ([#371](https://github.com/apollographql/apollo-platform-rs/pull/371)) by @BrynCooke

`apollo-http-server-telemetry` is a new crate providing a Tower `Layer` that instruments HTTP servers
with OpenTelemetry spans and metrics. Integrate via `ServiceBuilderExt::http_server_telemetry`.

Each request produces a `Server` span and four metrics:

- `http.server.request.duration`
- `http.server.active_requests`
- `http.server.request.body.size` (opt-in)
- `http.server.response.body.size` (opt-in)


