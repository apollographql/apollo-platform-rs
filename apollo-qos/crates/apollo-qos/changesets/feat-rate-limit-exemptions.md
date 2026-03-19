---
type: feat!
description: allow exempting requests from rate limits
---

`RateLimitLayer` key functions can now return `Option<Key>` or `RateLimitKey::Exempt` to bypass
rate limiting for specific requests. Exempt requests pass through without consuming quota or
recording metrics. This is useful when you have different policies for different request types,
such as unauthenticated vs authenticated users.

## Breaking changes

`RateLimitKey` is now an enum instead of a struct:

```rust
// Before
let key = RateLimitKey::new("client-ip");

// After
let key = RateLimitKey::Key("client-ip".into());
// or use the From impls
let key = RateLimitKey::from("client-ip");
```

`RateLimitKey::as_str()` now returns `Option<&str>` instead of `&str`, returning `None` for
`RateLimitKey::Exempt`:

```rust
// Before
let s: &str = key.as_str();

// After
let s: Option<&str> = key.as_str();
```

The `AsRef<str>` and `AsRef<[u8]>` implementations have been removed. Use `as_str()` instead.
