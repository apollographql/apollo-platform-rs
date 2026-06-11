---
type: feat
description: make all config struct fields pub
---

All fields on `HttpClientConfig` and its nine sub-config structs
(`TlsConfig`, `Http1Config`, `Http2Config`, `TcpConfig`, `TelemetryConfig`,
`MetricsConfig`, `SpansConfig`, `ProxyConfig`, `ClientAuthentication`) are
now `pub`. Users can now read and modify config values on instances
obtained via `Default::default()` or `parse_yaml`:

```rust
let mut config = HttpClientConfig::default();
config.connect_timeout = Duration::from_secs(5);
config.tls.danger_accept_invalid_certs = false;
config.http2.keep_alive_interval = Duration::from_secs(15);
let client = HttpClient::new(&config)?;
```
