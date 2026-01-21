---
type: feat
description: add newtypes for common configuration types
---

Introduces the `apollo_configuration::types` module, providing wrappers for several common types:
- `Duration` - wraps `std::time::Duration` with a human-readable duration format (e.g., "30s", "5m", "1h30m")
- `Url` - wraps `url::Url`
- `Regex` - wraps `regex::Regex`
- `HeaderName`, `HeaderValue`, `Method`, `Uri` - wrap `http` types
- `IpAddr`, `Ipv4Addr`, `Ipv6Addr` - wrap `std` IP address types
- `SocketAddr`, `SocketAddrV4`, `SocketAddrV6` - wrap `std` socket address types

And adds support for `apollo_redaction::Redacted<T>` and `HashMap<K, V>` as configuration values.
