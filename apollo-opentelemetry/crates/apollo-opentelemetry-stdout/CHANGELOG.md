# Changelog

All notable changes to **apollo-opentelemetry-stdout** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.4.0]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.

#### update opentelemetry dependencies to 0.33 ([#645](https://github.com/apollographql/apollo-platform-rs/pull/645)) by @rohan-b99

Upgrades `opentelemetry`, `opentelemetry_sdk` and `opentelemetry-proto` to 0.33.



## [0.3.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate is now licensed under MIT instead of the Elastic License 2.0.



## [0.2.3]

### 🔧 Other Changes

#### bump opentelemetry dependencies to 0.32 and trim default features ([#489](https://github.com/apollographql/apollo-platform-rs/pull/489)) by @BrynCooke

Upgrades `opentelemetry`, `opentelemetry_sdk`, and `opentelemetry-proto` to their
latest releases and disables default features on the crates that don't need them.


