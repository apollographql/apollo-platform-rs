---
type: feat
description: introduce apollo-http-cache-control
---

A new platform library crate for services that build one HTTP response from several upstream
responses and must send a `Cache-Control` header that allows no more caching than any upstream did.

`CacheControl::from_headers` reads a response's `Cache-Control` and `Age` headers following
RFC 9111: directive names match in any case, a repeated directive keeps its strictest value, and
commas inside quoted field lists do not split a directive. A `max-age`, `s-maxage`,
`stale-while-revalidate` or `stale-if-error` without a number of seconds, as in `max-age=soon`,
reads as zero, so a bad lifetime makes the response already stale. Reading never fails. A
response with no `Cache-Control` header reads as `None`.

`Combined` combines the upstream values, and `finish` returns the result. `no-store` and
`private` on any input carry through, `public` only when every input has it, and `max-age` is the
shortest lifetime left. A response with no `Cache-Control` header counts as `no-store`; to give
such responses a default lifetime instead, add `CacheControl::default().with_default_max_age(..)`
in their place. When nothing that governs caching is left, the result is `no-store`.

```rust
use apollo_http_cache_control::{CacheControl, Combined};

let combined: Combined = upstream_headers
    .iter()
    .map(|headers| CacheControl::from_headers(headers, received_at))
    .collect();
combined.finish().write_headers(response.headers_mut(), Instant::now());
```

`write_headers` writes `max-age` and `s-maxage` as the seconds left when the response is sent and
removes `Age`. `into_private` turns a value into one only a single user's cache may keep.
