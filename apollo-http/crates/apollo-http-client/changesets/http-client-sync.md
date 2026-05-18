---
type: feat
description: HttpClient is now Send + Sync
---

`HttpClient` is now `Send + Sync`, matching `reqwest::Client`, hyper-util's
`Client`, and other top-level HTTP clients in the ecosystem. Consumers can
now hold the client behind an `Arc`, pass it to APIs that require both
auto-traits (e.g. AWS Smithy's `HttpConnector`), and share a single
instance across threads without wrapping it in a `Mutex` or a tower buffer.
