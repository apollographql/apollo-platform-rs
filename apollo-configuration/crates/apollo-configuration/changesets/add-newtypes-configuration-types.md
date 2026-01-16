---
type: feat
description: add newtypes for common configuration types
---

Adds newtypes for common configuration types with improved error messages that
include the invalid value for debugging.

Available newtypes (in `types` module):
- `Duration` - human-readable duration parsing (e.g., "30s", "5m", "1h30m")
- `Url` - URL parsing
- `Regex` - regular expression parsing
- `HeaderName`, `HeaderValue`, `Method`, `Uri` - HTTP types
- `IpAddr`, `Ipv4Addr`, `Ipv6Addr` - IP address types
- `SocketAddr`, `SocketAddrV4`, `SocketAddrV6` - socket address types

Newtypes implement `Deserialize` directly, enabling use in any context including
containers like `HashMap<String, Url>`. All newtypes support wrapping with
`apollo_redaction::Redacted` for sensitive values.

Also adds `Validate` implementation for `HashMap<K, V>`.
