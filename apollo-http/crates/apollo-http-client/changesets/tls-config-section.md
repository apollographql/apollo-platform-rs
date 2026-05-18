---
type: refactor!
description: move danger_accept_invalid_certs under a new tls config section
---

`HttpClientConfig.danger_accept_invalid_certs` has moved into a new `tls`
section, alongside upcoming TLS settings.

**Migration:** update YAML configs from

```yaml
danger_accept_invalid_certs: true
```

to

```yaml
tls:
  danger_accept_invalid_certs: true
```
