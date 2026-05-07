---
type: feat
description: configure TCP socket options on outbound connections
---

Adds a `tcp` section to `HttpClientConfig` that applies to every outbound
connection regardless of HTTP protocol version:

```yaml
tcp:
  nodelay: true   # default — disable Nagle's algorithm to reduce tail
                  # latency on small request/response payloads
  keepalive: 60s  # default — idle period before TCP keep-alive probes
```

These defaults match the settings used by the Apollo Router's HTTP client,
so services migrating do not regress on tail latency or on silent
connection drops by intermediate proxies (load balancers, NATs).
