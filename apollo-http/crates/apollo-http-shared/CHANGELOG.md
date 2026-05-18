# Changelog

All notable changes to **apollo-http-shared** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1]

### ✨ Features

#### add `apollo-http-shared` crate with shared HTTP telemetry primitives ([#369](https://github.com/apollographql/apollo-platform-rs/pull/369)) by @BrynCooke

New internal crate providing building blocks for HTTP telemetry across Apollo platform crates:

- `CountingBody`: streaming body wrapper that counts bytes in flight and records the total to a histogram on drop, with support for span attributes and protocol version tagging
- `BodySizeGuard`: clonable handle to a deferred histogram recording, allowing both the body and the call site to contribute attributes before the value is recorded
- `ProtocolVersionCell`: write-once cell for tracking the negotiated HTTP protocol version, shared cheaply across clones
- `header_attr`: collects multi-value HTTP headers into OTel array attributes


