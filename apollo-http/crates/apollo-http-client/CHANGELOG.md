# Changelog

All notable changes to **apollo-http-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.8.0]

### 🔧 Other Changes

#### http.client.request.duration is measured with Tokio time ([#799](https://github.com/apollographql/apollo-platform-rs/pull/799)) by @BrynCooke

The client records `http.client.request.duration` with `tokio::time::Instant`, following
`apollo-opentelemetry`. Under paused Tokio time in a test, recorded durations follow
`tokio::time::advance`. The hidden, test-only `HttpClient::with_clock` is removed.



## [0.7.2]

### 🔧 Other Changes

#### require Rust 1.99 or newer ([#654](https://github.com/apollographql/apollo-platform-rs/pull/654)) by @rohan-b99

The crate now declares Rust 1.99 as its minimum supported Rust version. Cargo
reports the required version up front when an older toolchain tries to build it.



## [0.6.0]

### 🐛 Bug Fixes

#### hide TLS credentials and proxy URLs in configuration errors ([#540](https://github.com/apollographql/apollo-platform-rs/pull/540)) by @BrynCooke

Configuration error snippets now hide the client certificate, private key, CA bundle,
and outbound proxy URL.



## [0.5.0]

### 🔧 Other Changes

#### relicense under MIT ([#523](https://github.com/apollographql/apollo-platform-rs/pull/523)) by @SharkBaitDLS

This crate is now licensed under MIT instead of the Elastic License 2.0.



## [0.4.0]

### 💥 Breaking Changes

#### replace system resolver with hickory-dns; add dns.resolution_strategy config ([#483](https://github.com/apollographql/apollo-platform-rs/pull/483)) by @DMallare

DNS resolution now uses `hickory-resolver` instead of the system `getaddrinfo` call.

**Breaking change:** `hickory-resolver` does not consult `/etc/hosts`. Hostnames that were previously resolved via `/etc/hosts` entries (including entries injected by Docker or Kubernetes into containers) will no longer resolve unless they are present in DNS. Ensure any hostnames your service connects to are resolvable via DNS, or configure a local DNS server that covers them.

A new `dns.resolution_strategy` field in `HttpClientConfig` controls which IP address families are used for connection attempts:

- `auto` (default): queries both A and AAAA records in parallel; addresses tried IPv4-first
- `ipv4_only`: A records only
- `ipv6_only`: AAAA records only
- `ipv4_then_ipv6`: A records only; AAAA queried only when no A records exist
- `ipv6_then_ipv4`: AAAA records only; A queried only when no AAAA records exist

Use `ipv4_only` or `ipv6_only` in environments where one address family is non-functional to eliminate unnecessary connection attempts.


### ✨ Features

#### evict connections when DNS address set changes after TTL expiry ([#486](https://github.com/apollographql/apollo-platform-rs/pull/486)) by @DMallare

HTTP/1.1 and HTTP/2 connections are automatically evicted and re-established
when the DNS address set for a host changes after the TTL expires.

An optional `dns.ttl_override` field overrides the re-resolution schedule:

```yaml
dns:
  ttl_override: 5m
```

Use this if your DNS TTL is unusually short (causing excessive re-resolution)
or unusually long (causing slow detection of IP changes).

#### emit dns.lookup.duration metric on every DNS resolution ([#484](https://github.com/apollographql/apollo-platform-rs/pull/484)) by @DMallare

`apollo-http-client` now records a `dns.lookup.duration` histogram on every DNS
resolution attempt. Every data point carries `dns.question.name`; failed lookups
additionally set `error.type` (`host_not_found`, `timed_out`, or `_OTHER`).

Bucket boundaries follow the OTel DNS semantic conventions advisory boundaries.


### 🐛 Bug Fixes

#### H1 connection pool reconnects after the server closes the connection ([#519](https://github.com/apollographql/apollo-platform-rs/pull/519)) by @BrynCooke

When the server closed the TCP connection (e.g. by sending `Connection: close`
while the connection was held in the pool), the next request returned an error
from `poll_ready` instead of transparently reconnecting.

The pool now detects the stale connection before dispatching the request and
establishes a fresh one automatically. Callers see no change in behaviour for
healthy connections.

#### H2 connection pool reconnects after the remote closes the connection ([#513](https://github.com/apollographql/apollo-platform-rs/pull/513)) by @BrynCooke

When the remote sent GOAWAY or closed the TCP connection while an H2
connection was held in the pool, the next request returned a
`ChannelClosed` error instead of transparently reconnecting.

The pool now detects the stale connection before dispatching the request
and establishes a fresh one automatically. Callers see no change in
behaviour for healthy connections.



## [0.3.0]

### 💥 Breaking Changes

#### replace deprecated rustls-pemfile with rustls-pki-types ([#479](https://github.com/apollographql/apollo-platform-rs/pull/479)) by @SharkBaitDLS

`rustls-pemfile` is deprecated; PEM parsing is now done via `rustls-pki-types`
directly. The `source` field on `HttpClientError::TlsCertificateAuthoritiesInvalid`,
`TlsClientCertificateChainInvalid`, and `TlsClientKeyInvalid` has changed type from
`std::io::Error` to `rustls_pki_types::pem::Error`.



## [0.2.0]

### 💥 Breaking Changes

#### TLS configuration restructured ([#404](https://github.com/apollographql/apollo-platform-rs/pull/404)) by @BrynCooke

`HttpClientConfig.danger_accept_invalid_certs` has moved into a new `tls` section.

**Migration:**

```yaml
# Before
danger_accept_invalid_certs: true

# After
tls:
  danger_accept_invalid_certs: true
```

#### `HttpClientError` is now `#[non_exhaustive]` ([#386](https://github.com/apollographql/apollo-platform-rs/pull/386)) by @BrynCooke

Exhaustive `match` arms on `HttpClientError` must add a wildcard `_` arm.

### ✨ Features

#### Proxy support ([#386](https://github.com/apollographql/apollo-platform-rs/pull/386), [#405](https://github.com/apollographql/apollo-platform-rs/pull/405)) by @BrynCooke

Set `proxy.url` in `HttpClientConfig` to route all outbound connections through a proxy. HTTP requests are forwarded; HTTPS requests tunnel via `CONNECT`. The proxy password is stored as `Redacted<String>` and never appears in debug output or logs:

```yaml
proxy:
  url: "http://user:${PROXY_PASSWORD}@proxy.corp.example.com:3128"
```

A non-200 `CONNECT` response surfaces as `HttpClientError::ProxyTunnel { status }`. On proxied connections, `http.client.open_connections` and `http.client.connection.duration` carry `network.peer.address` and `network.peer.port` set to the proxy host; `server.address` and `server.port` continue to refer to the logical target.

#### TLS: custom CAs, mTLS, aws-lc-rs, and programmatic config ([#404](https://github.com/apollographql/apollo-platform-rs/pull/404), [#460](https://github.com/apollographql/apollo-platform-rs/pull/460)) by @BrynCooke, @DMallare

The `tls` section accepts a PEM CA bundle, a client certificate for mutual TLS, and a toggle for the OS native trust store:

```yaml
tls:
  # PEM bundle to trust; multiple certificates may be concatenated.
  certificate_authorities: ${file:./certs/internal-ca.pem}

  # When false, trusts only the supplied CAs (useful in air-gapped environments).
  use_native_certificate_store: true

  client_authentication:
    # PEM chain: leaf cert followed by any intermediates.
    certificate_chain: ${file:./certs/client.pem}

    # PEM-encoded unencrypted private key (PKCS#1, PKCS#8, or SEC1).
    key: ${file:./certs/client.key}
```

Both `certificate_authorities` and `client_authentication.key` are stored as `Redacted<String>`. Encrypted private keys and empty CA bundles fail at client construction with dedicated errors.

To inject a pre-built `rustls::ClientConfig` instead of YAML-driven TLS:

```rust
let tls: Arc<rustls::ClientConfig> = /* your FIPS or custom-CA config */;
let client = HttpClient::builder(HttpClientConfig::default())
    .with_tls_config(tls)
    .build()?;
```

The crate now links `aws-lc-rs` as its TLS crypto provider.

#### Unix domain socket support ([#396](https://github.com/apollographql/apollo-platform-rs/pull/396), [#431](https://github.com/apollographql/apollo-platform-rs/pull/431)) by @BrynCooke

`HttpClient` sends requests over Unix domain sockets. Build the URI with the `unix_uri` helper:

```rust
use apollo_http_client::unix_uri;

let uri = unix_uri("/var/run/app.sock")?
    .path_and_query("/health")
    .build()?;
```

On non-Unix platforms, a `unix://` request returns `HttpClientError::UnsupportedScheme`. The socket path is recorded as `server.address` in metrics and spans. The HTTP version over UDS follows `HttpClientConfig::protocol`, as with TCP. Two new error variants handle malformed socket URIs: `InvalidUnixSocketPath` and `NonUtf8UnixSocketPath`.

Client spans now record `server.port` on every TCP request, including when the port matches the scheme default (`80` for HTTP, `443` for HTTPS).

#### `HttpClient` accepts any request body ([#432](https://github.com/apollographql/apollo-platform-rs/pull/432)) by @BrynCooke

`HttpClient` implements `Service<Request<B>>` for any body `B` whose data is `Bytes` and whose error converts to `BoxError`. Pass `Full<Bytes>`, `StreamBody<S>`, or the output of a body-transforming Tower layer directly to the client. Call sites that wrapped their body in `.map_err(Into::into).boxed()` can drop it.

#### Public config fields ([#460](https://github.com/apollographql/apollo-platform-rs/pull/460)) by @DMallare

All fields on `HttpClientConfig` and its nine sub-config structs are now `pub`:

```rust
let mut config = HttpClientConfig::default();
config.connect_timeout = Duration::from_secs(5);
config.tls.danger_accept_invalid_certs = false;
config.http2.keep_alive_interval = Duration::from_secs(15);
let client = HttpClient::new(&config)?;
```

#### `HttpClient` is `Send + Sync` ([#403](https://github.com/apollographql/apollo-platform-rs/pull/403)) by @BrynCooke

Hold `HttpClient` behind an `Arc` and share it across threads without a `Mutex` or tower buffer.

#### TCP socket options ([#391](https://github.com/apollographql/apollo-platform-rs/pull/391)) by @BrynCooke

The new `tcp` section applies to all outbound connections:

```yaml
tcp:
  nodelay: true   # default — disables Nagle's algorithm
  keepalive: 60s  # default — idle period before keep-alive probes start
```



## [0.1.1]

### ✨ Features

#### add apollo-http-client with hyper-based HTTP client and OTel metrics ([#343](https://github.com/apollographql/apollo-platform-rs/pull/343)) by @BrynCooke

Introduces `apollo-http-client`, a Tower `Service` for sending HTTP requests with
full OpenTelemetry instrumentation following the HTTP client semantic conventions.

Key capabilities:

- Supports HTTP/1.1, HTTP/2, TLS
- Connection pooling with configurable idle timeouts and keep-alive
- Spans and metrics according to OTel semantic convention, such as: `request.duration`, `open_connections`
- End-user configurability for optional OTel metrics and spans


