//! HTTP client for Apollo platform services.
//!
//! Provides an [`HttpClient`] configured via [`HttpClientConfig`] and usable as a
//! Tower [`Service`]. Supports HTTP/1.1, HTTP/2, and automatic protocol negotiation
//! via ALPN ([`Protocol::Alpn`]).
//!
//! # Metrics
//!
//! Every request emits the following OpenTelemetry metrics:
//!
//! | Metric | Description | Key attributes |
//! |---|---|---|
//! | `http.client.active_requests` | In-flight request count | method, pool, server.address, server.port |
//! | `http.client.request.duration` | Request latency | method, pool, server.address, server.port, protocol.version, status or error.type |
//! | `http.client.request.body.size` | Bytes sent (opt-in) | method, pool, server.address, server.port, protocol.version, status |
//! | `http.client.response.body.size` | Bytes received (opt-in) | method, pool, server.address, server.port, status |
//! | `http.client.open_connections` | Open connection gauge | pool, server.address, server.port, protocol.version, connection.state |
//! | `http.client.connection.duration` | Connection lifetime | pool, server.address, server.port, protocol.version |
//!
//! All metrics also include `url.scheme` when `telemetry.metrics.url_scheme` is enabled.
//!
//! # Example
//! ```rust,no_run
//! use apollo_http_client::{HttpClient, HttpClientConfig, HttpBody, Protocol};
//! use http_body_util::{BodyExt, Empty};
//! use bytes::Bytes;
//! use std::time::Duration;
//! use tower::ServiceExt;
//!
//! # #[tokio::main]
//! # async fn main() {
//! let config = HttpClientConfig::builder()
//!     .protocol(Protocol::Alpn)
//!     .connect_timeout(Duration::from_secs(5))
//!     .build();
//! let client = HttpClient::new("my-upstream", &config).expect("valid config");
//!
//! let body: HttpBody = Empty::<Bytes>::new()
//!     .map_err(|e: std::convert::Infallible| match e {})
//!     .boxed();
//! let req = http::Request::builder()
//!     .method("GET")
//!     .uri("https://api.example.com/")
//!     .body(body)
//!     .unwrap();
//!
//! let _resp = client.oneshot(req).await.expect("request ok");
//! # }
//! ```
//!
//! [`Service`]: tower::Service

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod config;
mod error;
mod metrics;
mod protocol;
mod spans;
mod tls;

pub use apollo_configuration::types::HeaderName;
pub use client::HttpClient;
pub use config::{HttpClientConfig, HttpClientConfigBuilder, Protocol};
pub use error::HttpClientError;
pub use protocol::HttpBody;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_can_be_constructed_programmatically() {
        use std::num::NonZeroUsize;
        use std::time::Duration;
        let _config = HttpClientConfig::builder()
            .protocol(Protocol::Http2)
            .connect_timeout(Duration::from_secs(5))
            .http1_pool_max_idle_per_host(NonZeroUsize::new(5).unwrap())
            .http1_pool_idle_timeout(Duration::from_secs(60))
            .http2_connection_idle_timeout(Duration::from_secs(300))
            .http2_keep_alive_interval(Duration::from_secs(30))
            .http2_keep_alive_timeout(Duration::from_secs(20))
            .http2_keep_alive_while_idle(true)
            .build();
    }

    #[test]
    fn config_parses_from_yaml() {
        let config: HttpClientConfig = apollo_configuration::parse_yaml(
            r#"
            connect_timeout: 5s
            http1:
              pool_max_idle_per_host: 20
              pool_idle_timeout: 90s
            http2:
              connection_idle_timeout: 5m
              keep_alive_interval: 30s
              keep_alive_while_idle: true
            danger_accept_invalid_certs: false
            "#,
            &Default::default(),
        )
        .expect("should parse");

        assert_eq!(*config.connect_timeout, std::time::Duration::from_secs(5));
        assert_eq!(config.http1.pool_max_idle_per_host.get(), 20);
        assert_eq!(
            *config.http1.pool_idle_timeout,
            std::time::Duration::from_secs(90)
        );
        assert_eq!(
            *config.http2.connection_idle_timeout,
            std::time::Duration::from_secs(300)
        );
        assert_eq!(
            *config.http2.keep_alive_interval,
            std::time::Duration::from_secs(30)
        );
        assert!(config.http2.keep_alive_while_idle);
        assert!(!config.danger_accept_invalid_certs);
    }

    #[test]
    fn config_defaults_are_sensible() {
        let config = HttpClientConfig::default();
        assert_eq!(*config.connect_timeout, std::time::Duration::from_secs(10));
        assert_eq!(config.http1.pool_max_idle_per_host.get(), 10);
        assert_eq!(
            *config.http1.pool_idle_timeout,
            std::time::Duration::from_secs(90)
        );
        assert_eq!(
            *config.http2.connection_idle_timeout,
            std::time::Duration::from_secs(300)
        );
        assert_eq!(
            *config.http2.keep_alive_interval,
            std::time::Duration::from_secs(30)
        );
        assert!(config.http2.keep_alive_while_idle);
        assert!(!config.danger_accept_invalid_certs);
    }

    #[test]
    fn json_schema_snapshot() {
        insta::assert_json_snapshot!(
            apollo_configuration::export_json_schema::<HttpClientConfig>()
        );
    }
}
