---
type: feat!
description: replace system resolver with hickory-dns; add dns.resolution_strategy config
---

DNS resolution now uses `hickory-resolver` instead of the system `getaddrinfo` call.

**Breaking change:** `hickory-resolver` does not consult `/etc/hosts`. Hostnames that were previously resolved via `/etc/hosts` entries (including entries injected by Docker or Kubernetes into containers) will no longer resolve unless they are present in DNS. Ensure any hostnames your service connects to are resolvable via DNS, or configure a local DNS server that covers them.

A new `dns.resolution_strategy` field in `HttpClientConfig` controls which IP address families are used for connection attempts:

- `auto` (default): queries both A and AAAA records; addresses tried in DNS response order
- `ipv4_only`: A records only
- `ipv6_only`: AAAA records only
- `ipv4_then_ipv6`: IPv4 preferred, falls back to IPv6
- `ipv6_then_ipv4`: IPv6 preferred, falls back to IPv4

Use `ipv4_only` or `ipv6_only` in environments where one address family is non-functional to eliminate unnecessary connection attempts.
