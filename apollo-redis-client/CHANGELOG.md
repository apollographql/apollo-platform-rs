# Changelog

All notable changes to **apollo-redis-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.7.0]

### 🔧 Other Changes

#### Redis pool and operation durations are measured with Tokio time ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

`db.client.connection.create_time`, `db.client.connection.wait_time`,
`db.client.connection.use_time` and `db.client.operation.duration` are recorded with
`tokio::time::Instant`, following `apollo-opentelemetry`. Under paused Tokio time in a test,
recorded durations follow `tokio::time::advance`.



## [0.6.2]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.5.0]

### 🐛 Bug Fixes

#### hide Redis connection URLs in configuration errors ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Configuration error snippets now hide connection URLs in both the single-server
`url` field and the cluster `urls` list.



## [0.1.0]

### ✨ Features

#### introduce observable Redis/Valkey client library ([#321](https://github.com/apollographql/apollo-platform-rs/pull/321)) by @goto-bus-stop

Introduce a connection pool based on [redis-rs] that:

- emits metrics about the pool's state, and spans and metrics for Redis commands
- supports single Redis servers and Redis Cluster deployments
- can be created from shared, end-user-friendly config


