//! Integration tests for `HttpClient` against real HTTP servers.
//!
//! Each test spawns a local axum server on an OS-assigned port, performs one or more
//! requests through `HttpClient`, and asserts the resulting OTel metric snapshot.
//! A mock clock (`Clock::mock()`) is injected so that `http.client.request.duration`
//! values are deterministic (always 0 s, since the mock is never advanced).
//!
//! ## Non-determinism mitigation
//!
//! - **`server.port`** — OS-assigned port is normalized to `"<port>"` by the
//!   `snapshot!` macro via an insta filter.
//! - **`http.client.connection.duration`** — wall-clock `sum`/`min`/`max` vary per
//!   run; the metric is dropped via a metric view in [`integration_context`] and
//!   tested separately in [`h1_connection_duration_is_recorded`].

use std::net::SocketAddr;
use std::time::Duration;

use apollo_http_client::{HttpBody, HttpClient, HttpClientConfig};
use apollo_opentelemetry::metrics::Clock;
use apollo_opentelemetry_test::{
    TelemetryContext, assert_metric, assert_metrics_snapshot, assert_spans_snapshot,
};
use axum::Router;
use axum::routing::{get, post};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper_util::rt::{TokioExecutor, TokioIo};
use indoc::indoc;
use opentelemetry_sdk::metrics::{Aggregation, Instrument, StreamBuilder};
use tower::ServiceExt as _;

// --- Infrastructure -------------------------------------------------------

/// Returns a [`TelemetryContext`] that drops `http.client.connection.duration`.
///
/// The metric's wall-clock `sum`/`min`/`max` are non-deterministic; dropping it
/// from the snapshot context keeps metric snapshots stable across runs.
/// Its existence is still verified by [`h1_connection_duration_is_recorded`].
fn integration_context() -> TelemetryContext {
    TelemetryContext::builder()
        .with_view(|instrument: &Instrument| {
            if instrument.name() == "http.client.connection.duration" {
                Some(
                    StreamBuilder::default()
                        .with_aggregation(Aggregation::Drop)
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .build()
}

/// Wraps `assert_metrics_snapshot!` with an insta filter that normalizes the
/// OS-assigned `server.port` to `"<port>"` before comparing or storing snapshots.
macro_rules! snapshot {
    ($ctx:expr, @$snapshot:literal) => {{
        insta::with_settings!({
            filters => [
                (r#"server\.port: "\d+""#, r#"server.port: "<port>""#),
            ]
        }, {
            assert_metrics_snapshot!($ctx, @$snapshot);
        });
    }};
}

/// Wraps `assert_spans_snapshot!` normalizing OS-assigned port in `server.port`
/// and `url.full`.
macro_rules! span_snapshot {
    ($ctx:expr, @$snapshot:literal) => {{
        insta::with_settings!({
            filters => [
                (r#"server\.port: "\d+""#, r#"server.port: "<port>""#),
                (r#"url\.full: "http://127\.0\.0\.1:\d+/"#, r#"url.full: "http://127.0.0.1:<port>/"#),
            ]
        }, {
            assert_spans_snapshot!($ctx, @$snapshot);
        });
    }};
}

async fn spawn_server(router: Router) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    addr
}

/// Creates a client using a mock clock so `request.duration` records 0 elapsed
/// (the mock clock is never advanced). This makes duration snapshot values
/// deterministic across all test runs.
fn new_client(config: &HttpClientConfig) -> HttpClient {
    let (clock, _mock) = Clock::mock();
    HttpClient::with_clock("test-pool", config, clock).expect("valid config")
}

fn parse_config(yaml: &str) -> HttpClientConfig {
    apollo_configuration::parse_yaml(yaml, &Default::default()).expect("valid config")
}

fn default_config() -> HttpClientConfig {
    parse_config("{}")
}

fn config_with_body_size() -> HttpClientConfig {
    parse_config(indoc! {"
        telemetry:
          metrics:
            request_body_size: true
            response_body_size: true
            url_scheme: true
    "})
}

fn empty_body() -> HttpBody {
    Full::new(Bytes::new())
        .map_err(|e: std::convert::Infallible| match e {})
        .boxed()
}

fn bytes_body(b: Bytes) -> HttpBody {
    Full::new(b)
        .map_err(|e: std::convert::Infallible| match e {})
        .boxed()
}

// --- H1: success path -----------------------------------------------------

/// A successful GET records all six metrics with the expected values, including
/// body size metrics (enabled via `config_with_body_size()`).
/// `http.client.connection.duration` is verified separately in
/// [`h1_connection_duration_is_recorded`].
#[tokio::test]
async fn h1_successful_get_records_all_metrics() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route("/", get(|| async { "hello" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&config_with_body_size())
        .oneshot(req)
        .await
        .expect("request ok");
    // Consume the body so response.body.size records actual bytes ("hello" = 5 B).
    resp.into_body().collect().await.unwrap();

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.body.size
      description: Size of HTTP request bodies sent by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.response.body.size
      description: Size of HTTP response bodies received by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 5
            min: 5
            max: 5
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 0
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// A POST with a 1 KiB body records `http.client.request.body.size` sum = 1024.
#[tokio::test]
async fn h1_post_request_body_size_recorded() {
    let ctx = integration_context();

    let addr =
        spawn_server(Router::new().route("/", post(|_body: axum::body::Bytes| async { "ok" })))
            .await;

    let req = http::Request::builder()
        .method(http::Method::POST)
        .uri(format!("http://{addr}/"))
        .body(bytes_body(Bytes::from(vec![0u8; 1024])))
        .unwrap();

    let resp = new_client(&config_with_body_size())
        .oneshot(req)
        .await
        .expect("request ok");
    drop(resp);

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: POST
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.body.size
      description: Size of HTTP request bodies sent by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: POST
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 1024
            min: 1024
            max: 1024
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 0
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: POST
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.response.body.size
      description: Size of HTTP response bodies received by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: POST
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// Dropping the response without reading records 0 bytes for `response.body.size`.
/// The guard must fire even if the body is never polled.
#[tokio::test]
async fn h1_response_body_dropped_unread_records_zero_bytes() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route("/", get(|| async { "hello world" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&config_with_body_size())
        .oneshot(req)
        .await
        .expect("request ok");
    drop(resp); // body never read

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.body.size
      description: Size of HTTP request bodies sent by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.response.body.size
      description: Size of HTTP response bodies received by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- H1: error cases ------------------------------------------------------

/// A 404 response records `http.response.status_code: 404` and `error.type: "404"`
/// on the request duration histogram.
#[tokio::test]
async fn h1_4xx_response_records_status_and_error_type() {
    let ctx = integration_context();

    let addr =
        spawn_server(Router::new().route("/", get(|| async { http::StatusCode::NOT_FOUND }))).await;

    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("request ok");
    assert_eq!(resp.status(), http::StatusCode::NOT_FOUND);
    drop(resp);

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: "404"
              http.request.method: GET
              http.response.status_code: "404"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// A 500 response records `error.type: "500"` and `http.response.status_code: 500`.
#[tokio::test]
async fn h1_5xx_response_records_error_type() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route(
        "/",
        get(|| async { http::StatusCode::INTERNAL_SERVER_ERROR }),
    ))
    .await;

    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("request ok");
    assert_eq!(resp.status(), http::StatusCode::INTERNAL_SERVER_ERROR);
    drop(resp);

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: "500"
              http.request.method: GET
              http.response.status_code: "500"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- H1: connection state -------------------------------------------------

/// `http.client.open_connections` is tracked: the connection transitions
/// between active (during request) and idle (when returned to pool) and returns
/// to zero once the connection is closed.
#[tokio::test]
async fn h1_open_connections_tracked() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("request ok");
    // Consume body so the connection can be returned to the pool.
    resp.into_body().collect().await.unwrap();

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// `http.client.connection.duration` is recorded for every established connection.
/// Verified separately because the wall-clock sum value is non-deterministic.
#[tokio::test]
async fn h1_connection_duration_is_recorded() {
    let ctx = TelemetryContext::new();

    let addr = spawn_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    new_client(&default_config())
        .oneshot(req)
        .await
        .expect("request ok");

    assert_metric!(ctx, "http.client.connection.duration");
}

/// Idle connections are freed immediately when the client is dropped — not deferred
/// until the next eviction task wakeup. `http.client.connection.duration` is recorded
/// synchronously on drop, proving the connection was freed right away.
///
/// Uses `client.clone()` for the request so the original `client` remains alive until
/// the explicit `drop(client)`, making the timing unambiguous.
#[tokio::test]
async fn h1_connections_freed_immediately_on_client_drop() {
    let ctx = TelemetryContext::new();
    let addr = spawn_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let client = new_client(&default_config());
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    // Use a clone so `client` retains the HostSender — connection is idle in pool.
    let resp = client.clone().oneshot(req).await.expect("request ok");
    resp.into_body().collect().await.unwrap();

    // Drop should free the idle connection immediately.
    drop(client);
    assert_metric!(ctx, "http.client.connection.duration");
}

// --- H1: pool behaviour ---------------------------------------------------

/// Two sequential requests to the same host both succeed; cumulative
/// `request.duration` count = 2 is recorded correctly.
#[tokio::test]
async fn h1_pool_reuses_connection_for_same_host() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let client = new_client(&default_config());

    for _ in 0..2 {
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(format!("http://{addr}/"))
            .body(empty_body())
            .unwrap();
        let resp = client.clone().oneshot(req).await.expect("request ok");
        // Consume body to release the connection back to the pool.
        resp.into_body().collect().await.unwrap();
    }

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 1
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 2
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 2
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- Chaos / fault-injection ----------------------------------------------

/// Spawns a raw TCP listener that accepts connections but never sends any data.
///
/// This simulates a server that completes the TCP handshake but stalls during
/// TLS negotiation — the client sends a ClientHello and waits indefinitely for
/// a ServerHello that never arrives.
async fn spawn_stall_server() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            // Hold the socket open for a long time so the client stalls.
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(60)).await;
                drop(socket);
            });
        }
    });
    addr
}

/// Spawns a raw TCP listener that immediately closes each accepted connection.
///
/// This simulates a server that drops the connection before reading the request
/// body — exercising the error path where the client is mid-body-send.
async fn spawn_drop_server() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            drop(socket);
        }
    });
    addr
}

/// Cancelling a request mid-flight must not leak metric guards.
///
/// All RAII guards (`ActiveGuard`, `RecordDurationGuard`, `RecordValueGuard`)
/// must fire on `Drop` even when the request future is cancelled via
/// `tokio::time::timeout`. In particular:
///
/// - `active_requests` must return to 0.
/// - `request.duration` must record one observation (without `error.type`,
///   because the `match` arm that sets it never ran before cancellation).
///
/// `request.body.size` is NOT asserted here: when the future is cancelled,
/// the `CountingBody` may still be held by hyper's connection task and its
/// guard fires asynchronously, making the timing non-deterministic.
#[tokio::test]
async fn h1_request_cancelled_guards_fire() {
    // Drop request.body.size in addition to connection.duration: the CountingBody
    // may be dropped asynchronously from hyper's connection task after cancellation,
    // making its recording timing non-deterministic.
    let ctx = TelemetryContext::builder()
        .with_view(|instrument: &Instrument| match instrument.name() {
            "http.client.connection.duration" | "http.client.request.body.size" => Some(
                StreamBuilder::default()
                    .with_aggregation(Aggregation::Drop)
                    .build()
                    .unwrap(),
            ),
            _ => None,
        })
        .build();

    let addr = spawn_server(Router::new().route(
        "/",
        get(|| async {
            tokio::time::sleep(Duration::MAX).await;
            ""
        }),
    ))
    .await;

    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    // Timeout fires before the server responds — future is dropped.
    let _ = tokio::time::timeout(
        Duration::from_millis(100),
        new_client(&default_config()).oneshot(req),
    )
    .await;

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// When the server closes the connection while the client is sending the
/// request body, all RAII guards must still fire and `error.type: "_OTHER"`
/// must be recorded on the duration histogram.
///
/// `request.body.size` is excluded from the snapshot: the number of body bytes
/// polled before hyper detects the TCP close is OS-scheduling-dependent.
#[tokio::test]
async fn h1_server_closes_during_request_body() {
    let ctx = TelemetryContext::builder()
        .with_view(|instrument: &Instrument| match instrument.name() {
            "http.client.connection.duration" | "http.client.request.body.size" => Some(
                StreamBuilder::default()
                    .with_aggregation(Aggregation::Drop)
                    .build()
                    .unwrap(),
            ),
            _ => None,
        })
        .build();

    let addr = spawn_drop_server().await;

    // 64 KiB body — large enough that the client cannot send it before the
    // server closes the TCP connection.
    let body = bytes_body(Bytes::from(vec![0u8; 65536]));
    let req = http::Request::builder()
        .method(http::Method::POST)
        .uri(format!("http://{addr}/"))
        .body(body)
        .unwrap();

    let _ = new_client(&default_config()).oneshot(req).await;

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: POST
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: POST
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// H1 configuration records `error.type: "_OTHER"` when the TCP connection is
/// refused. All RAII guards fire; `http.client.open_connections` is never
/// incremented because the `ConnectionStateGuard` is created only after a
/// successful TCP connection and HTTP handshake.
#[tokio::test]
async fn h1_connection_refused_records_error() {
    let ctx = TelemetryContext::new();

    let config = parse_config("connect_timeout: 1s");
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri("http://127.0.0.1:1/")
        .body(empty_body())
        .unwrap();

    let err = new_client(&config)
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    assert_metrics_snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// When the server accepts the TCP connection but stalls during the TLS
/// handshake, `connect_timeout` fires and the request fails with
/// `error.type: "_OTHER"`. `http.client.open_connections` is never
/// incremented because the connection was never established.
#[tokio::test]
async fn connect_timeout_fires_during_tls_handshake() {
    let ctx = TelemetryContext::new();

    let addr = spawn_stall_server().await;
    let config = parse_config("connect_timeout: 100ms\ndanger_accept_invalid_certs: true");
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("https://{addr}/"))
        .body(empty_body())
        .unwrap();

    let err = new_client(&config)
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// When the server accepts the TCP connection but immediately closes it before
/// sending any HTTP bytes, `error.type: "_OTHER"` is recorded. The connection
/// state guard does fire (the TCP handshake succeeded and a `ConnectionStateGuard`
/// was created), but both counters return to zero when the client is dropped.
#[tokio::test]
async fn h1_server_closes_before_response() {
    let ctx = integration_context();

    let addr = spawn_drop_server().await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let err = new_client(&default_config())
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// Spawns a raw TCP server that sends valid HTTP/1.1 response headers and a
/// partial chunked body, then closes the TCP connection without the terminal
/// `0\r\n\r\n` chunk.
///
/// The client receives a `200 OK` status from the headers but gets a
/// connection-close error when it tries to read the body to completion.
async fn spawn_headers_then_close_server() -> SocketAddr {
    use tokio::io::AsyncWriteExt as _;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let _ = socket
                .write_all(
                    b"HTTP/1.1 200 OK\r\n\
                      content-type: text/plain\r\n\
                      transfer-encoding: chunked\r\n\
                      \r\n\
                      7\r\npartial\r\n",
                )
                .await;
            // Dropping `socket` closes the TCP connection without the terminal chunk.
        }
    });
    addr
}

/// When the server sends response headers and then closes the connection before
/// the body is complete, `request.duration` records the status code from the
/// headers and `response.body.size` records however many bytes arrived.
#[tokio::test]
async fn h1_server_drops_connection_after_headers() {
    let ctx = integration_context();

    let addr = spawn_headers_then_close_server().await;

    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("headers received");
    // Consume the body to completion — fails because the terminal chunk never arrives.
    let _ = resp.into_body().collect().await;

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- H2: infrastructure ---------------------------------------------------

/// Spawns a local H2c (HTTP/2 cleartext, no TLS) server.
///
/// Unlike [`spawn_server`], this uses `hyper::server::conn::http2` directly so
/// that the client can connect with H2 prior-knowledge without TLS negotiation.
async fn spawn_h2c_server(router: Router) -> SocketAddr {
    use hyper::server::conn::http2;
    use hyper_util::service::TowerToHyperService;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let io = TokioIo::new(stream);
            let svc = TowerToHyperService::new(router.clone());
            tokio::spawn(async move {
                http2::Builder::new(TokioExecutor::new())
                    .serve_connection(io, svc)
                    .await
                    .ok();
            });
        }
    });

    addr
}

fn h2_config() -> HttpClientConfig {
    parse_config("protocol: http2")
}

/// Returns a [`TelemetryContext`] that records only `http.client.open_connections`.
///
/// Used in H2 connection-state tests to keep snapshots focused without the noise
/// of request-level metrics. `http.client.connection.duration` is tested
/// separately in [`h2_connection_duration_is_recorded`].
fn h2_connections_context() -> TelemetryContext {
    TelemetryContext::builder()
        .with_view(|instrument: &Instrument| {
            if instrument.name() != "http.client.open_connections" {
                Some(
                    StreamBuilder::default()
                        .with_aggregation(Aggregation::Drop)
                        .build()
                        .unwrap(),
                )
            } else {
                None
            }
        })
        .build()
}

// --- H2: error path -------------------------------------------------------

/// H2 configuration does not panic on a connection-refused error; `error.type: "_OTHER"`
/// is recorded on `http.client.request.duration`.
#[tokio::test]
async fn h2_connection_refused_records_error() {
    let ctx = TelemetryContext::new();

    let config = parse_config("protocol: http2\nconnect_timeout: 1s");
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri("http://127.0.0.1:1/")
        .body(empty_body())
        .unwrap();

    let _ = new_client(&config).oneshot(req).await;

    assert_metrics_snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// When an H2c server accepts the TCP connection but immediately closes it,
/// the HTTP/2 handshake succeeds (the client sends its preface before the FIN
/// arrives) but the subsequent request fails. `error.type: "_OTHER"` is
/// recorded. `http.client.open_connections` is incremented then returned to
/// zero on connection close, and `connection.duration` is emitted.
#[tokio::test]
async fn h2_server_closes_before_handshake() {
    let ctx = integration_context();

    let addr = spawn_drop_server().await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let err = new_client(&h2_config())
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// When the server closes the H2 connection while a request is in-flight, the
/// request fails with `error.type: "_OTHER"`. Open connection counters return
/// to zero and all RAII metric guards fire correctly.
#[tokio::test]
async fn h2_server_closes_connection_during_request() {
    use hyper::server::conn::http2;
    use hyper_util::service::TowerToHyperService;

    let ctx = integration_context();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let io = TokioIo::new(stream);
        // Handler sleeps forever; connection is dropped from the outside after
        // the request arrives.
        let svc = TowerToHyperService::new(Router::new().route(
            "/",
            get(|| async {
                tokio::time::sleep(Duration::MAX).await;
                ""
            }),
        ));
        let conn = http2::Builder::new(TokioExecutor::new()).serve_connection(io, svc);
        tokio::pin!(conn);
        // Drive the connection long enough for the request to arrive, then
        // close it. The client's in-flight request will get a stream or
        // connection error.
        let _ = tokio::time::timeout(Duration::from_millis(50), &mut conn).await;
        // conn is dropped here, closing the TCP connection.
    });

    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let err = new_client(&h2_config())
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- H2: success path -----------------------------------------------------

/// A successful H2 GET records all metrics with `network.protocol.version: "2"`,
/// including body size metrics (enabled explicitly).
#[tokio::test]
async fn h2_successful_get_records_all_metrics() {
    let ctx = integration_context();

    let addr = spawn_h2c_server(Router::new().route("/", get(|| async { "hello" }))).await;
    let config = parse_config(indoc! {"
        protocol: http2
        telemetry:
          metrics:
            request_body_size: true
            response_body_size: true
            url_scheme: true
    "});
    let client = new_client(&config);
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = client.clone().oneshot(req).await.expect("request ok");
    resp.into_body().collect().await.unwrap();
    drop(client);

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.body.size
      description: Size of HTTP request bodies sent by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    - name: http.client.response.body.size
      description: Size of HTTP response bodies received by the client
      unit: By
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
              url.scheme: http
            count: 1
            sum: 5
            min: 5
            max: 5
            bounds:
              - 0
              - 1024
              - 4096
              - 16384
              - 65536
              - 262144
              - 1048576
              - 4194304
              - 16777216
            bucket_counts:
              - 0
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// A 404 response over H2 records `http.response.status_code: 404` and
/// `error.type: "404"` on the request duration histogram, with
/// `network.protocol.version: "2"`.
#[tokio::test]
async fn h2_4xx_response_records_status_and_error_type() {
    let ctx = integration_context();

    let addr =
        spawn_h2c_server(Router::new().route("/", get(|| async { http::StatusCode::NOT_FOUND })))
            .await;
    let client = new_client(&h2_config());
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = client.clone().oneshot(req).await.expect("request ok");
    assert_eq!(resp.status(), http::StatusCode::NOT_FOUND);
    drop(resp);
    drop(client);

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: "404"
              http.request.method: GET
              http.response.status_code: "404"
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- H2: connection state -------------------------------------------------

/// After completed requests the H2 connection stays `idle: 1` as long as the
/// client is alive (the singleton holds it open for reuse), dropping to
/// `idle: 0` only when the client is dropped.
///
/// This contrasts with H1, where pooled connections sit in `active` state
/// between requests (idle is only set during `poll_ready`).
#[tokio::test]
async fn h2_connection_stays_idle_between_requests() {
    let ctx = h2_connections_context();

    let addr = spawn_h2c_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let client = new_client(&h2_config());

    for _ in 0..2 {
        let req = http::Request::builder()
            .method(http::Method::GET)
            .uri(format!("http://{addr}/"))
            .body(empty_body())
            .unwrap();
        let resp = client.clone().oneshot(req).await.expect("request ok");
        resp.into_body().collect().await.unwrap();
    }

    // Connection is held open by the singleton — idle while no requests are in flight.
    snapshot!(ctx, @r#"
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 1
        is_monotonic: false
        temporality: Cumulative
    "#);

    drop(client);

    // Connection released when the client (and its singleton) is dropped.
    snapshot!(ctx, @r#"
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    "#);
}

/// `http.client.connection.duration` is recorded for H2 connections with
/// `network.protocol.version: "2"`. Verified with `assert_metric!` because the
/// wall-clock sum is non-deterministic.
#[tokio::test]
async fn h2_connection_duration_is_recorded() {
    let ctx = TelemetryContext::new();

    let addr = spawn_h2c_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    new_client(&h2_config())
        .oneshot(req)
        .await
        .expect("request ok");

    assert_metric!(
        ctx,
        "http.client.connection.duration",
        "network.protocol.version" = "2"
    );
}

/// Idle H2 connections are freed immediately when the client is dropped.
/// See [`h1_connections_freed_immediately_on_client_drop`] for the rationale.
#[tokio::test]
async fn h2_connections_freed_immediately_on_client_drop() {
    let ctx = TelemetryContext::new();
    let addr = spawn_h2c_server(Router::new().route("/", get(|| async { "ok" }))).await;
    let client = new_client(&h2_config());
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = client.clone().oneshot(req).await.expect("request ok");
    resp.into_body().collect().await.unwrap();

    drop(client);
    assert_metric!(
        ctx,
        "http.client.connection.duration",
        "network.protocol.version" = "2"
    );
}

// --- Auto: infrastructure -------------------------------------------------

/// Spawns a local TLS server that advertises only `h2` in its ALPN extension.
///
/// The server uses a self-signed certificate; clients must set
/// `danger_accept_invalid_certs: true`.
async fn spawn_tls_h2_server(router: Router) -> SocketAddr {
    use std::sync::Arc;

    use hyper::server::conn::http2;
    use hyper_util::service::TowerToHyperService;
    use rcgen::{CertificateParams, KeyPair};
    use rustls::ServerConfig;
    use rustls::crypto::ring as ring_crypto;
    use tokio_rustls::TlsAcceptor;

    let key_pair = KeyPair::generate().unwrap();
    let params = CertificateParams::new(vec!["127.0.0.1".to_string()]).unwrap();
    let cert = params.self_signed(&key_pair).unwrap();
    let cert_der = cert.der().clone();
    let key_der = rustls::pki_types::PrivateKeyDer::Pkcs8(key_pair.serialize_der().into());

    let mut server_config =
        ServerConfig::builder_with_provider(Arc::new(ring_crypto::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert_der], key_der)
            .unwrap();
    server_config.alpn_protocols = vec![b"h2".to_vec()];
    let acceptor = TlsAcceptor::from(Arc::new(server_config));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let acceptor = acceptor.clone();
            let router = router.clone();
            tokio::spawn(async move {
                let Ok(tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let io = TokioIo::new(tls_stream);
                let svc = TowerToHyperService::new(router);
                http2::Builder::new(TokioExecutor::new())
                    .serve_connection(io, svc)
                    .await
                    .ok();
            });
        }
    });

    addr
}

fn auto_config() -> HttpClientConfig {
    parse_config("protocol: alpn\ndanger_accept_invalid_certs: true")
}

// --- Auto: error path -----------------------------------------------------

/// When `Protocol::Alpn` cannot connect, `error.type: "_OTHER"` is recorded
/// with `network.protocol.version: "1.1"` — the initial placeholder assigned
/// before ALPN negotiation. The guard `.set()` call that would update the
/// version to `"2"` is only reached on a successful response, so the error
/// path always records the initial version.
#[tokio::test]
async fn auto_connection_refused_records_error() {
    let ctx = TelemetryContext::new();

    let config = parse_config("protocol: alpn\nconnect_timeout: 1s");
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri("http://127.0.0.1:1/")
        .body(empty_body())
        .unwrap();

    let err = new_client(&config)
        .oneshot(req)
        .await
        .expect_err("should fail");
    assert!(matches!(
        err,
        apollo_http_client::HttpClientError::Request(_)
    ));

    assert_metrics_snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: connecting
              network.protocol.version: unknown
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              error.type: _OTHER
              http.request.method: GET
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "1"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- Auto: success path ---------------------------------------------------

/// With `Protocol::Alpn` over plain HTTP the connection falls back to HTTP/1.1.
/// All metrics record `network.protocol.version: "1.1"`.
#[tokio::test]
async fn auto_plain_http_uses_h1() {
    let ctx = integration_context();

    let addr = spawn_server(Router::new().route("/", get(|| async { "hello" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&parse_config("protocol: alpn"))
        .oneshot(req)
        .await
        .expect("request ok");
    resp.into_body().collect().await.unwrap();

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: connecting
              network.protocol.version: unknown
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "1.1"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

/// With `Protocol::Alpn` over TLS, ALPN negotiates HTTP/2.
/// Connection-level metrics (`open_connections`) record `version: "2"` from
/// the start. Request-level metrics are initially registered as "1.1" (before
/// the protocol is known) and updated to "2" via `TrackGuard::set` /
/// `RecordDurationGuard::set` once the response arrives — except
/// `request.body.size`, which is moved into the body stream before the
/// protocol is known.
#[tokio::test]
async fn auto_negotiates_h2_over_tls() {
    let ctx = integration_context();

    let addr = spawn_tls_h2_server(Router::new().route("/", get(|| async { "hello" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("https://{addr}/"))
        .body(empty_body())
        .unwrap();

    let resp = new_client(&auto_config())
        .oneshot(req)
        .await
        .expect("request ok");
    resp.into_body().collect().await.unwrap();

    snapshot!(ctx, @r#"
    - name: http.client.active_requests
      description: Number of HTTP requests currently in flight
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.request.method: GET
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.open_connections
      description: Number of open connections in the HTTP client pool
      unit: "{connection}"
      data:
        type: Sum
        data_points:
          - attributes:
              http.connection.state: active
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: connecting
              network.protocol.version: unknown
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
          - attributes:
              http.connection.state: idle
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            value: 0
        is_monotonic: false
        temporality: Cumulative
    - name: http.client.request.duration
      description: Duration of HTTP client requests
      unit: s
      data:
        type: Histogram
        data_points:
          - attributes:
              http.request.method: GET
              http.response.status_code: "200"
              network.protocol.version: "2"
              pool.name: test-pool
              server.address: 127.0.0.1
              server.port: "<port>"
            count: 1
            sum: 0
            min: 0
            max: 0
            bounds:
              - 0.005
              - 0.01
              - 0.025
              - 0.05
              - 0.075
              - 0.1
              - 0.25
              - 0.5
              - 0.75
              - 1
              - 2.5
              - 5
              - 7.5
              - 10
            bucket_counts:
              - 1
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
              - 0
        temporality: Cumulative
    "#);
}

// --- Spans --------------------------------------------------------------------

/// A successful GET emits an OTel Client span with the required HTTP semantic
/// convention attributes.
#[tokio::test]
async fn h1_records_client_span() {
    let ctx = integration_context();
    let addr = spawn_server(Router::new().route("/", get(|| async { "hello" }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();
    let _ = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("ok");

    span_snapshot!(ctx, @r#"
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        http.request.method: GET
        http.response.status_code: "200"
        network.protocol.version: "1.1"
        server.address: 127.0.0.1
        server.port: "<port>"
        url.full: "http://127.0.0.1:<port>/"
    "#);
}

/// A 4xx response sets `error.type` on the span and marks the span status as Error.
#[tokio::test]
async fn h1_4xx_sets_span_error_status() {
    let ctx = integration_context();
    let addr =
        spawn_server(Router::new().route("/", get(|| async { http::StatusCode::NOT_FOUND }))).await;
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap();
    let _ = new_client(&default_config())
        .oneshot(req)
        .await
        .expect("ok");

    span_snapshot!(ctx, @r#"
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        error.type: "404"
        http.request.method: GET
        http.response.status_code: "404"
        network.protocol.version: "1.1"
        server.address: 127.0.0.1
        server.port: "<port>"
        url.full: "http://127.0.0.1:<port>/"
      status: Error
    "#);
}

/// Opt-in body size span attributes record the actual bytes sent and received.
#[tokio::test]
async fn h1_span_records_opt_in_body_sizes() {
    let ctx = integration_context();
    let addr =
        spawn_server(Router::new().route("/", post(|_body: axum::body::Bytes| async { "hello" })))
            .await;
    let config = parse_config(indoc! {"
        telemetry:
          spans:
            request_body_size: true
            response_body_size: true
    "});
    let req = http::Request::builder()
        .method(http::Method::POST)
        .uri(format!("http://{addr}/"))
        .body(bytes_body(Bytes::from(vec![0u8; 10])))
        .unwrap();
    let resp = new_client(&config).oneshot(req).await.expect("ok");
    resp.into_body().collect().await.unwrap();

    span_snapshot!(ctx, @r#"
    - name: POST
      span_kind: Client
      is_sampled: true
      attributes:
        http.request.body.size: "10"
        http.request.method: POST
        http.response.body.size: "5"
        http.response.status_code: "200"
        network.protocol.version: "1.1"
        server.address: 127.0.0.1
        server.port: "<port>"
        url.full: "http://127.0.0.1:<port>/"
    "#);
}

/// Request and response headers are captured as span attributes when configured.
#[tokio::test]
async fn h1_captures_request_and_response_headers() {
    let ctx = integration_context();
    let addr = spawn_server(Router::new().route(
        "/",
        get(|| async {
            let mut resp = axum::response::Response::new(axum::body::Body::empty());
            resp.headers_mut()
                .insert("x-trace-id", "trace-abc".parse().unwrap());
            resp
        }),
    ))
    .await;
    let config = parse_config(indoc! {"
        telemetry:
          spans:
            request_headers:
              - x-request-id
            response_headers:
              - x-trace-id
    "});
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .header("x-request-id", "req-123")
        .body(empty_body())
        .unwrap();
    let _ = new_client(&config).oneshot(req).await.expect("ok");

    span_snapshot!(ctx, @r#"
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        http.request.header.x-request-id: "[\"req-123\"]"
        http.request.method: GET
        http.response.header.x-trace-id: "[\"trace-abc\"]"
        http.response.status_code: "200"
        network.protocol.version: "1.1"
        server.address: 127.0.0.1
        server.port: "<port>"
        url.full: "http://127.0.0.1:<port>/"
    "#);
}
