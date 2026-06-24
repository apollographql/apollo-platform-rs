---
type: feat
description: add DNS resolver and resolution_strategy config
---

DNS resolution now uses `hickory-resolver` instead of the system
`getaddrinfo` call. Hickory speaks the DNS wire protocol directly,
surfacing record TTLs that the system resolver does not expose.

A new `dns.resolution_strategy` field in `HttpClientConfig` controls
which IP address families are used for connection attempts:

- `auto` (default): both IPv4 and IPv6 via Happy Eyeballs
- `ipv4_only`: A records only
- `ipv6_only`: AAAA records only
- `ipv4_then_ipv6`: IPv4 preferred, falls back to IPv6
- `ipv6_then_ipv4`: IPv6 preferred, falls back to IPv4

Use `ipv4_only` or `ipv6_only` in environments where one address family
is non-functional to eliminate unnecessary connection attempts.
