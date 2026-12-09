---
type: refactor
description: http.client.request.duration is measured with Tokio time
---

The client records `http.client.request.duration` with `tokio::time::Instant`, following
`apollo-opentelemetry`. Under paused Tokio time in a test, recorded durations follow
`tokio::time::advance`. The hidden, test-only `HttpClient::with_clock` is removed.
