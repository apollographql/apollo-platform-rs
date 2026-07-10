---
type: feat
description: chunked SigV4 streaming for large request bodies
---

`SigV4SigningLayer` now streams large request bodies using
`STREAMING-AWS4-HMAC-SHA256-PAYLOAD` rather than buffering them in memory.
Bodies above `buffered_threshold` (default 1 MiB) are split into `chunk_size`
pieces (default 64 KiB); each chunk is signed in a chain and forwarded
immediately. The body bytes are never held in memory whole.

Use `with_thresholds` to tune both values:

```rust
let layer = SigV4SigningLayer::with_thresholds(
    &config,
    http_client,
    4 * 1024 * 1024, // buffered_threshold: 4 MiB
    128 * 1024,      // chunk_size: 128 KiB
)
.await;
```

`chunk_size` must be at least `MIN_CHUNK_SIZE` (8 KiB); smaller values panic at
construction.
