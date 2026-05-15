---
type: feat
description: support mutual TLS client authentication
---

The `tls` section accepts a `client_authentication` block carrying the
client certificate chain and unencrypted private key. When set, the client
presents the cert during the TLS handshake, enabling mTLS against servers
that require it:

```yaml
tls:
  client_authentication:
    # PEM chain: leaf cert followed by any intermediates needed to chain
    # up to a CA the server trusts.
    certificate_chain: ${file:./certs/client.pem}

    # PEM-encoded unencrypted private key (PKCS#1, PKCS#8, or SEC1).
    key: ${file:./certs/client.key}
```

Both fields are stored as `Redacted<String>`. Encrypted private keys are
detected up front and rejected with a dedicated error rather than the
generic "no key found" path. Servers that do not require client
authentication continue to work — the cert is offered but not required.
