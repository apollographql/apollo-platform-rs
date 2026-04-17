---
type: feat
description: introduce observable Redis/Valkey client library
---

Introduce a connection pool based on [redis-rs] that:
- emits metrics about the pool's state, and spans and metrics for Redis commands
- supports single Redis servers and Redis Cluster deployments
- can be created from shared, end-user-friendly config
