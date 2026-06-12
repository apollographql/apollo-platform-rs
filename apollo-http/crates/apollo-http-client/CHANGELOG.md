# Changelog

All notable changes to **apollo-http-client** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.0]

### 💥 Breaking Changes

#### move danger_accept_invalid_certs under a new tls config section ([#404](https://github.com/apollographql/apollo-platform-rs/pull/404)) by @BrynCooke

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

#### route outbound HTTP and HTTPS requests through a proxy server ([#386](https://github.com/apollographql/apollo-platform-rs/pull/386)) by @BrynCooke

Set `proxy.url` in `HttpClientConfig` to route all outbound connections through
a proxy. HTTP requests are forwarded through the proxy; HTTPS requests are
tunnelled via `CONNECT`.

```yaml
proxy:
  url: "http://proxy.corp.example.com:3128"
```

Basic authentication is supported via credentials embedded in the URL. The
password is never written to debug output or logs. Use env-var expansion to
keep credentials out of configuration files:

```yaml
proxy:
  url: "http://user:${PROXY_PASSWORD}@proxy.corp.example.com:3128"
```

A non-200 response to a `CONNECT` request surfaces as a new
`HttpClientError::ProxyTunnel { status }` variant.

**Breaking change:** `HttpClientError` is now marked `#[non_exhaustive]` so
future variants can be added without further breaking changes. Exhaustive
`match` arms on `HttpClientError` must add a wildcard `_` arm.


### ✨ Features

#### make all config struct fields pub ([#460](https://github.com/apollographql/apollo-platform-rs/pull/460)) by @DMallare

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

#### introduce HttpClientBuilder with with_tls_config ([#460](https://github.com/apollographql/apollo-platform-rs/pull/460)) by @DMallare

`HttpClient::builder(config).with_tls_config(arc).build()` lets callers inject
a pre-built `rustls::ClientConfig`, bypassing the YAML-driven TLS configuration:

```rust
let tls: Arc<rustls::ClientConfig> = /* your FIPS or custom-CA config */;
let client = HttpClient::builder(HttpClientConfig::default())
    .with_tls_config(tls)
    .build()?;
```

#### switch TLS crypto provider from ring to aws-lc-rs ([#460](https://github.com/apollographql/apollo-platform-rs/pull/460)) by @DMallare

`apollo-http-client` now links `aws-lc-rs` as its rustls crypto provider.
`ring` is no longer in the dependency tree.

#### HttpClient accepts any request body, not just BoxBody ([#432](https://github.com/apollographql/apollo-platform-rs/pull/432)) by @BrynCooke

`HttpClient` implements `Service<Request<B>>` for any body `B` whose data is
`Bytes` and whose error converts to `BoxError`. Pass `Full<Bytes>`,
`StreamBody<S>`, or the output of a body-transforming Tower layer straight to
the client:

```rust
use bytes::Bytes;
use http_body_util::Full;
use tower::ServiceExt;

let req = http::Request::builder()
    .method("POST")
    .uri("https://api.example.com/")
    .body(Full::new(Bytes::from_static(b"payload")))
    .unwrap();

let _resp = client.oneshot(req).await?;
```

Call sites that wrapped their body in `.map_err(Into::into).boxed()` can drop it.

#### route `unix://` requests through `HttpClient` ([#431](https://github.com/apollographql/apollo-platform-rs/pull/431)) by @BrynCooke

`HttpClient` now sends requests over Unix domain sockets. Build the URI with
the `unix_uri` helper:

```rust
use apollo_http_client::unix_uri;

let uri = unix_uri("/var/run/app.sock")?
    .path_and_query("/health")
    .build()?;
// Send `uri` through `HttpClient` like any other request URI.
```

On non-Unix, sending a `unix://` request returns
`HttpClientError::UnsupportedScheme`.

`unix://` metrics and spans record the socket path as `server.address`.

Client spans now record `server.port` on every TCP request, including when the
port matches the scheme default (`80` for HTTP, `443` for HTTPS). Previous
releases omitted the attribute on default ports; the OTel HTTP client span
semconv marks it Required.

#### groundwork for Unix domain socket connections ([#396](https://github.com/apollographql/apollo-platform-rs/pull/396)) by @BrynCooke

Lays the groundwork for upcoming Unix domain socket support. This release adds
the connector and pool plumbing for both HTTP/1.1 and HTTP/2 over Unix sockets
but does not yet route `unix://` requests through `HttpClient` — that lands in
a subsequent release.

Unix domain socket paths are not directly supported by the `http::Uri` API,
so apollo-http-client uses an encoding scheme. You can build an `http::Uri`
for a unix domain socket path using the new `unix_uri(path: &str)` function.
This helper is the only supported way to create unix domain socket URLs.

Non-UTF-8 socket paths are not supported. Two new `HttpClientError`
variants are added:

- `InvalidUnixSocketPath` — the `unix://` URI authority could not be decoded
- `NonUtf8UnixSocketPath` — the decoded bytes are not valid UTF-8

`HttpClientConfig::protocol` selects the HTTP version over UDS just as it does
over TCP. ALPN always uses HTTP/1.1, because there is no TLS for UDS.

#### support mutual TLS client authentication ([#404](https://github.com/apollographql/apollo-platform-rs/pull/404)) by @BrynCooke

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

#### support custom CA bundles in TLS configuration ([#404](https://github.com/apollographql/apollo-platform-rs/pull/404)) by @BrynCooke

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

#### HttpClient is now Send + Sync ([#403](https://github.com/apollographql/apollo-platform-rs/pull/403)) by @BrynCooke

`HttpClient` is now `Send + Sync`, matching `reqwest::Client`, hyper-util's
`Client`, and other top-level HTTP clients in the ecosystem. Consumers can
now hold the client behind an `Arc`, pass it to APIs that require both
auto-traits (e.g. AWS Smithy's `HttpConnector`), and share a single
instance across threads without wrapping it in a `Mutex` or a tower buffer.

#### emit `network.peer.*` on connection metrics when proxied ([#405](https://github.com/apollographql/apollo-platform-rs/pull/405)) by @BrynCooke

When a request is routed through a proxy, `http.client.open_connections` and
`http.client.connection.duration` now also carry `network.peer.address` and
`network.peer.port` set to the proxy host and port. `server.address` and
`server.port` continue to refer to the logical target.

This makes it possible to tell from telemetry alone whether a request went
through a proxy, which proxy was used, and whether a connect failure was
proxy-side or target-side. The attributes follow the OpenTelemetry HTTP
semantic conventions and are omitted on direct connections.

#### configure TCP socket options on outbound connections ([#391](https://github.com/apollographql/apollo-platform-rs/pull/391)) by @BrynCooke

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


