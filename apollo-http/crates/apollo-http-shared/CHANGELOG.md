# Changelog

All notable changes to **apollo-http-shared** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.0]

### 💥 Breaking Changes

#### update opentelemetry dependencies to 0.33 ([#645](https://github.com/apollographql/apollo-platform-rs/pull/645)) by @rohan-b99

Upgrades `opentelemetry` and `opentelemetry-semantic-conventions` to 0.33.
Header attributes and body telemetry take and return `opentelemetry` 0.33 types
such as `KeyValue` and `Context`, so callers must use `opentelemetry` 0.33 as
well.


### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.2.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate is now licensed under MIT instead of the Elastic License 2.0.



## [0.1.1]

### ✨ Features

#### add `apollo-http-shared` crate ([#369](https://github.com/apollographql/apollo-platform-rs/pull/369)) by @BrynCooke

New crate providing shared HTTP telemetry primitives: byte-counting body wrappers, deferred histogram recording, protocol version tracking, and header attribute collection.


