---
type: feat!
description: add http_header attribute for returning error fields as HTTP headers
---

Error struct fields can now be annotated with `#[http_header("Header-Name")]` to
automatically include them as HTTP response headers when using the Tower middleware.

```rust
#[http_status(429)]
RateLimitExceeded {
    #[http_header("Retry-After")]
    retry_after: u64,
},
```

For `Option<T>` fields, headers are only included when the value is `Some`.

**Breaking Changes**

- `Error::http_status()` now returns `http::StatusCode` instead of `u16`. Update
  comparisons from `error.http_status() == 404` to
  `error.http_status() == http::StatusCode::NOT_FOUND`.
- `CatalogVariantEntry.http_status` changed from `u16` to `http::StatusCode`.
