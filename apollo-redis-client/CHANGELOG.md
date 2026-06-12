# Changelog

All notable changes to **apollo-redis-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0]

### 🔧 Other Changes

#### inherit quanta from workspace dependencies ([#406](https://github.com/apollographql/apollo-platform-rs/pull/406)) by @DMallare

No user-visible change. The `quanta` crate is now inherited from the workspace's
centralized dependency entry rather than declared per-crate. Version and behaviour are
unchanged.



## [0.1.0]

### ✨ Features

#### introduce observable Redis/Valkey client library ([#321](https://github.com/apollographql/apollo-platform-rs/pull/321)) by @goto-bus-stop

Introduce a connection pool based on [redis-rs] that:

- emits metrics about the pool's state, and spans and metrics for Redis commands
- supports single Redis servers and Redis Cluster deployments
- can be created from shared, end-user-friendly config


