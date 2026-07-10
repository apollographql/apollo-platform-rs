---
type: feat
description: evict connections when DNS address set changes after TTL expiry
---

HTTP/1.1 and HTTP/2 connections are automatically evicted and re-established
when the DNS address set for a host changes after the TTL expires.

An optional `dns.ttl_override` field overrides the re-resolution schedule:

```yaml
dns:
  ttl_override: 5m
```

Use this if your DNS TTL is unusually short (causing excessive re-resolution)
or unusually long (causing slow detection of IP changes).
