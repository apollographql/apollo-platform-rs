---
type: feat
description: add configuration support for common types
---

Adds a configuration support for common types, not the following types are covered:
- `std::time::Duration` - human-readable format (`30s`, `5m`, `1h30m`)
- `std::net::IpAddr`, `Ipv4Addr`, `Ipv6Addr`
- `url::Url`
- `http::Method`, `http::Uri`, `http::HeaderName`, `http::HeaderValue`
- `regex::Regex`
- Container types: `Option<T>`, `Vec<T>`, `Box<T>`, `Arc<T>`

External types are re-exported from the `types` module so users don't need
additional dependencies in their `Cargo.toml`.