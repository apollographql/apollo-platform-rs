---
type: feat
description: configure DNS resolution strategy for hostname lookups
---

Adds a `dns_resolution_strategy` field to `HttpClientConfig` that controls
which IP address families are queried when resolving hostnames:

```yaml
dns_resolution_strategy: ipv4_then_ipv6  # default
```

Available strategies:

| Value | Behaviour |
|---|---|
| `ipv4_only` | Query A records only |
| `ipv6_only` | Query AAAA records only |
| `ipv4_and_ipv6` | Query A and AAAA records in parallel |
| `ipv6_then_ipv4` | Try AAAA first; fall back to A |
| `ipv4_then_ipv6` | Try A first; fall back to AAAA (default) |

Use `ipv6_only` or `ipv6_then_ipv4` in IPv6-only or IPv6-preferred
environments to avoid unnecessary A-record queries.
