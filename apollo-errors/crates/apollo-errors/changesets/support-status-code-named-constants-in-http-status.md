---
type: feat
description: support StatusCode::* named constants in #[http_status(...)]
---

`#[http_status(...)]` now accepts `http::StatusCode` path expressions in addition to integer literals.

```rust
// Before — integer literal only
#[http_status(404)]
NotFound,

// After — named constant also accepted
#[http_status(StatusCode::NOT_FOUND)]
NotFound,
```

Named constants are emitted verbatim in the generated `http_status()` body, bypassing `http_status_from_u16` entirely. Invalid paths (e.g `StatusCode::MADE_UP`) produce a rustc compile error. Integer literals continue to work unchanged.
