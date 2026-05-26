//! Integration tests for `unix://` URI routing through [`apollo_http_client::HttpClient`].
#![allow(unused_imports)]

#[macro_use]
mod common;

use apollo_http_client::HttpClientError;
use bytes::Bytes;
use http_body_util::BodyExt as _;
use tower::ServiceExt as _;

use common::*;

#[cfg(unix)]
mod unix_tests {
    use apollo_http_client::unix_uri;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    use axum::Router;
    use axum::routing::get;

    use super::*;

    /// A `unix://` request dispatched through `HttpClient` exchanges a response over the
    /// Unix socket and emits a request-duration metric whose `server.address` is the
    /// decoded socket path, with no `server.port` attribute.
    #[tokio::test]
    async fn unix_request_routes_through_unix_connector() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let path = spawn_unix_server(
            tmp.path(),
            Router::new().route("/", get(|| async { "hello unix" })),
        )
        .await;

        let uri = unix_uri(&path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let resp = new_client(&default_config())
            .oneshot(req)
            .await
            .expect("request ok");
        assert_eq!(resp.status(), http::StatusCode::OK);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"hello unix");

        // The request-level metric carries the decoded socket path and omits
        // `server.port` — proving the unix branch reached metric recording.
        assert_metric!(
            ctx,
            "http.client.request.duration",
            "server.address" = path.as_str()
        );
        assert_metric_attr_absent(&ctx, "http.client.request.duration", "server.port");
    }

    /// One `HttpClient` instance routes `http://` and `unix://` requests to separate
    /// transports; both responses are returned correctly.
    #[tokio::test]
    async fn http_and_unix_coexist_on_one_client() {
        let tmp = tempfile::tempdir().unwrap();
        let unix_path = spawn_unix_server(
            tmp.path(),
            Router::new().route("/", get(|| async { "from unix" })),
        )
        .await;
        let tcp_addr = spawn_server(Router::new().route("/", get(|| async { "from tcp" }))).await;

        let client = new_client(&default_config());

        let unix_request_uri = unix_uri(&unix_path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let unix_req = http::Request::builder()
            .method(http::Method::GET)
            .uri(unix_request_uri)
            .body(empty_body())
            .unwrap();
        let unix_resp = client.clone().oneshot(unix_req).await.expect("unix ok");
        assert_eq!(
            unix_resp.into_body().collect().await.unwrap().to_bytes(),
            Bytes::from_static(b"from unix"),
        );

        let tcp_req = http::Request::builder()
            .method(http::Method::GET)
            .uri(format!("http://{tcp_addr}/"))
            .body(empty_body())
            .unwrap();
        let tcp_resp = client.clone().oneshot(tcp_req).await.expect("tcp ok");
        assert_eq!(
            tcp_resp.into_body().collect().await.unwrap().to_bytes(),
            Bytes::from_static(b"from tcp"),
        );
    }

    /// `protocol: http2` configured on `HttpClient` routes `unix://` requests over a
    /// prior-knowledge HTTP/2 connection on the Unix socket. The response's protocol
    /// version proves the h2 sender path was selected, and the request-duration
    /// metric carries `network.protocol.version = "2"` with the decoded socket path
    /// as `server.address`.
    #[tokio::test]
    async fn http2_unix_request_negotiates_h2() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "h2" }))).await;

        let client = new_client(&parse_config("protocol: http2"));
        let uri = unix_uri(&path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let resp = client.oneshot(req).await.expect("request ok");
        assert_eq!(resp.version(), http::Version::HTTP_2);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"h2");

        assert_metric!(
            ctx,
            "http.client.request.duration",
            "network.protocol.version" = "2",
            "server.address" = path.as_str()
        );
        assert_metric_attr_absent(&ctx, "http.client.request.duration", "server.port");
    }

    /// `protocol: alpn` falls back to HTTP/1.1 for `unix://` because there's no TLS on
    /// the socket to negotiate ALPN over. The response is HTTP/1.1 and the
    /// request-duration metric carries `network.protocol.version = "1.1"`.
    #[tokio::test]
    async fn alpn_unix_falls_back_to_http1() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "h1" }))).await;

        let client = new_client(&parse_config("protocol: alpn"));
        let uri = unix_uri(&path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let resp = client.oneshot(req).await.expect("request ok");
        assert_eq!(resp.version(), http::Version::HTTP_11);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"h1");

        assert_metric!(
            ctx,
            "http.client.request.duration",
            "network.protocol.version" = "1.1",
            "server.address" = path.as_str()
        );
        assert_metric_attr_absent(&ctx, "http.client.request.duration", "server.port");
    }

    /// A `unix://` URI whose authority isn't valid hex fails dispatch with the
    /// typed `InvalidUnixSocketPath` variant, and the metric placeholder
    /// `<invalid socket path>` is recorded instead of the raw authority.
    #[tokio::test]
    async fn unix_invalid_hex_authority_returns_invalid_unix_socket_path() {
        let ctx = TelemetryContext::new();

        // `http::Uri` accepts this as a reg-name authority, but `hex::decode`
        // rejects the non-hex characters.
        let uri = http::Uri::builder()
            .scheme("unix")
            .authority("not-hex-zz")
            .path_and_query("/")
            .build()
            .expect("uri builds");
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let err = new_client(&default_config())
            .oneshot(req)
            .await
            .expect_err("should fail");
        assert!(
            matches!(&err, HttpClientError::InvalidUnixSocketPath { .. }),
            "expected InvalidUnixSocketPath, got {err:?}",
        );

        assert_metric!(
            ctx,
            "http.client.request.duration",
            "server.address" = "<invalid socket path>"
        );
    }

    /// Proxy configuration only governs TCP/TLS dispatch — `unix://` requests
    /// reach the socket directly. Configure an `HttpClient` with a proxy URL
    /// pointing at a port that would refuse a real connect; the request still
    /// succeeds because it never touches the proxy path.
    #[tokio::test]
    async fn unix_request_bypasses_proxy_configuration() {
        let tmp = tempfile::tempdir().unwrap();
        let path = spawn_unix_server(
            tmp.path(),
            Router::new().route("/", get(|| async { "no proxy here" })),
        )
        .await;

        let config = parse_config("proxy:\n  url: http://127.0.0.1:1\n");

        let uri = unix_uri(&path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let resp = new_client(&config).oneshot(req).await.expect("request ok");
        assert_eq!(resp.status(), http::StatusCode::OK);
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"no proxy here");
    }

    /// The TCP and Unix connection pools on a single `HttpClient` are independent.
    /// After one request to each transport, the open-connections gauge records two
    /// idle entries with disjoint `server.address` attributes — one TCP, one Unix.
    #[tokio::test]
    async fn unix_and_tcp_pools_are_independent() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let unix_path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "u" }))).await;
        let tcp_addr = spawn_server(Router::new().route("/", get(|| async { "t" }))).await;

        let client = new_client(&default_config());
        let unix_request_uri = unix_uri(&unix_path)
            .unwrap()
            .path_and_query("/")
            .build()
            .unwrap();
        let unix_req = http::Request::builder()
            .method(http::Method::GET)
            .uri(unix_request_uri)
            .body(empty_body())
            .unwrap();
        let _ = client
            .clone()
            .oneshot(unix_req)
            .await
            .expect("unix ok")
            .into_body()
            .collect()
            .await
            .unwrap();

        let tcp_req = http::Request::builder()
            .method(http::Method::GET)
            .uri(format!("http://{tcp_addr}/"))
            .body(empty_body())
            .unwrap();
        let _ = client
            .clone()
            .oneshot(tcp_req)
            .await
            .expect("tcp ok")
            .into_body()
            .collect()
            .await
            .unwrap();

        assert_metric!(
            ctx,
            "http.client.open_connections",
            value: 1,
            "server.address" = unix_path.as_str(),
            "http.connection.state" = "idle"
        );
        assert_metric!(
            ctx,
            "http.client.open_connections",
            value: 1,
            "server.address" = "127.0.0.1",
            "http.connection.state" = "idle"
        );
    }
}

#[cfg(not(unix))]
mod non_unix_tests {
    use super::*;

    /// On non-Unix platforms, `HttpClient::new` succeeds with the default config and
    /// a subsequent `unix://` request fails at dispatch with `UnsupportedScheme`.
    #[tokio::test]
    async fn unix_request_returns_unsupported_scheme() {
        let client = new_client(&default_config());

        // Build a `unix://` URI by hand — `unix_uri` is `#[cfg(unix)]` so it isn't
        // exported here. The hex-encoded authority round-trips through `http::Uri`.
        // Hex below decodes to "/tmp/test.sock".
        let uri = http::Uri::builder()
            .scheme("unix")
            .authority("2f746d702f746573742e736f636b")
            .path_and_query("/")
            .build()
            .expect("uri builds");
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(uri)
            .body(empty_body())
            .unwrap();

        let err = client.oneshot(req).await.expect_err("should fail");
        assert!(
            matches!(&err, HttpClientError::UnsupportedScheme { scheme } if scheme == "unix"),
            "expected UnsupportedScheme {{ scheme: \"unix\" }}, got {err:?}",
        );
    }
}
