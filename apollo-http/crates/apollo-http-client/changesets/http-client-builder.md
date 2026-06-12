---
type: feat
description: introduce HttpClientBuilder with with_tls_config
---

`HttpClient::builder(config).with_tls_config(arc).build()` lets callers inject
a pre-built `rustls::ClientConfig`, bypassing the YAML-driven TLS configuration:

```rust
let tls: Arc<rustls::ClientConfig> = /* your FIPS or custom-CA config */;
let client = HttpClient::builder(HttpClientConfig::default())
    .with_tls_config(tls)
    .build()?;
```
