---
type: feat
description: add `SharedConcurrencyLimitLayer` for sharing a concurrency limit across multiple service stacks
---

`ConcurrencyLimitLayer` allocates a new semaphore each time it is layered onto a service,
so applying it to multiple stacks gives each an independent limit. The new
`SharedConcurrencyLimitLayer` (created via `ConcurrencyLimitLayer::shared()`) pre-allocates
a single semaphore that is reused across all services built from it.
