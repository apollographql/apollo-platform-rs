---
type: feat
description: support custom CA bundles in TLS configuration
---

The `tls` section accepts a PEM-encoded CA bundle and an explicit toggle for
the OS native certificate store, so operators can trust subgraphs that use
private or enterprise CAs without changing the host trust store:

```yaml
tls:
  # PEM bundle to trust; multiple certificates may be concatenated.
  certificate_authorities: ${file:./certs/internal-ca.pem}

  # When true (default), the supplied CAs are added to the OS native store;
  # set false to trust only the supplied CAs (useful in air-gapped envs).
  use_native_certificate_store: true
```

`certificate_authorities` is stored as `Redacted<String>` so the raw PEM
never appears in `Debug` or `Display` output. Invalid PEM, empty bundles, and
configurations with no trust anchors fail fast at client construction.
