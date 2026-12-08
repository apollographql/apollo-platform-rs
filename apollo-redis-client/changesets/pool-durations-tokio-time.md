---
type: refactor
description: Redis pool and operation durations are measured with Tokio time
---

`db.client.connection.create_time`, `db.client.connection.wait_time`,
`db.client.connection.use_time` and `db.client.operation.duration` are recorded with
`tokio::time::Instant`, following `apollo-opentelemetry`. Under paused Tokio time in a test,
recorded durations follow `tokio::time::advance`.
