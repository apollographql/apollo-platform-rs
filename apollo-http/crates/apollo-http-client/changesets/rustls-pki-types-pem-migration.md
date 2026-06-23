---
type: fix!
description: replace deprecated rustls-pemfile with rustls-pki-types
---

`rustls-pemfile` is deprecated; PEM parsing is now done via `rustls-pki-types`
directly. The `source` field on `HttpClientError::TlsCertificateAuthoritiesInvalid`,
`TlsClientCertificateChainInvalid`, and `TlsClientKeyInvalid` has changed type from
`std::io::Error` to `rustls_pki_types::pem::Error`.
