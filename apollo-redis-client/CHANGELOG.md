# Changelog

All notable changes to **apollo-redis-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.5.0]

### 🐛 Bug Fixes

#### mark Redis connection URLs as secret in the generated JSON Schema ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Redis connection URLs (both the single-server `url` and the cluster `urls` list) are now marked secret in the exported JSON Schema, and get their own schema definition rather than sharing the plain URL type's. A diagnostic for one of these fields no longer shows the raw value in its snippet.



## [0.1.0]

### ✨ Features

#### introduce observable Redis/Valkey client library ([#321](https://github.com/apollographql/apollo-platform-rs/pull/321)) by @goto-bus-stop

Introduce a connection pool based on [redis-rs] that:

- emits metrics about the pool's state, and spans and metrics for Redis commands
- supports single Redis servers and Redis Cluster deployments
- can be created from shared, end-user-friendly config


