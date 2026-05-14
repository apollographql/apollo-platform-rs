// Items in this module are used by `#[cfg(test)]` tests but are not yet wired into
// `HttpClient` — that happens in RR-834. This `allow(dead_code)` will be removed at
// that point and any remaining dead items will surface naturally.
#![allow(dead_code)]

use std::borrow::Cow;
use std::ffi::OsString;
use std::future::Future;
use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::time::Instant;

use apollo_opentelemetry::metrics::{
    FutureExt, HistogramExt, RecordDurationGuard, TrackGuard, UpDownCounterExt,
};
use http::uri::Authority;
use hyper::client::conn::http1;
use hyper_util::client::pool;
use hyper_util::rt::{TokioExecutor, TokioIo};
use opentelemetry::KeyValue;
use opentelemetry::metrics::UpDownCounter;
use tokio::net::UnixStream;
use tower::Service;
use tower::ServiceExt as _;

use super::{
    HostSender, HttpBody, PoolKey, ProtocolVersionCell, retain_predicate, spawn_eviction_task,
};
use crate::error::HttpClientError;
use crate::metrics::{ConnectionMetrics, STATE_ACTIVE, STATE_IDLE};

// ---- Path / authority conversion --------------------------------------------

// `unix://` URIs hex-encode the socket path bytes into the URI authority — e.g.
// `/var/run/app.sock` becomes `unix://2f7661722f72756e2f6170702e736f636b/`.
//
// `http::Uri` (RFC 3986) restricts the authority to host characters: ASCII letters,
// digits, and `-`, `_`, `~`, `.`. It rejects `/` and percent-encoded `%2F`, so neither
// `unix:///var/run/app.sock` nor `unix://%2Fvar%2Frun%2Fapp.sock` parses. Hex digits
// are a strict subset of valid host chars and round-trip unambiguously, so they are
// the only encoding that fits cleanly. The convention matches hyperlocal and bollard.
// Base64 is unsuitable — its alphabet includes `/` and `+`, which `Authority` rejects.

/// Converts a Unix socket path into a URI authority by hex-encoding its bytes.
///
/// Returns an error for an empty path, the only input that produces an invalid authority —
/// hex digits are otherwise always valid host characters.
pub(crate) fn path_to_authority(path: &Path) -> Result<Authority, http::uri::InvalidUri> {
    let encoded = hex::encode(path.as_os_str().as_bytes());
    Authority::try_from(encoded.as_bytes())
}

/// Converts a `unix://` URI authority back into the Unix socket path.
///
/// Only the host portion of the authority is decoded — any port suffix (e.g. the `:0`
/// used by [hyperlocal]) is ignored.
///
/// [hyperlocal]: https://github.com/softprops/hyperlocal
pub(crate) fn authority_to_path(authority: &Authority) -> Result<PathBuf, HttpClientError> {
    let bytes = hex::decode(authority.host())
        .map_err(|source| HttpClientError::InvalidUnixSocketPath { source })?;
    Ok(PathBuf::from(OsString::from_vec(bytes)))
}

/// Returns a lossless display form of a Unix socket path for the `server.address`
/// metric attribute.
///
/// UTF-8 paths pass through unchanged; non-UTF-8 paths fall back to the same hex
/// encoding used in the URI authority, so `server.address` always uniquely identifies
/// the socket rather than silently embedding U+FFFD replacement characters.
pub(crate) fn path_to_metric_address(path: &Path) -> Cow<'_, str> {
    match path.to_str() {
        Some(s) => Cow::Borrowed(s),
        None => Cow::Owned(hex::encode(path.as_os_str().as_bytes())),
    }
}

// ---- Connection state -------------------------------------------------------

/// Tracks the `http.client.open_connections` state for a Unix-socket HTTP/1.1 connection.
///
/// Starts active on construction. Transitions between active and idle as requests
/// start and complete. Decrements the current state counter on drop.
struct ConnectionState {
    guard: TrackGuard<i64>,
    idle_since: Option<Instant>,
}

impl ConnectionState {
    fn new(counter: &UpDownCounter<i64>, base_attrs: Vec<KeyValue>) -> Self {
        Self {
            guard: counter.track(base_attrs),
            idle_since: None,
        }
    }

    fn is_active(&self) -> bool {
        self.idle_since.is_none()
    }

    fn transition_to_idle(&mut self) {
        if self.is_active() {
            self.guard
                .set(KeyValue::new("http.connection.state", STATE_IDLE));
            self.idle_since = Some(Instant::now());
        }
    }

    fn transition_to_active(&mut self) {
        if !self.is_active() {
            self.guard
                .set(KeyValue::new("http.connection.state", STATE_ACTIVE));
            self.idle_since = None;
        }
    }

    fn idle_since(&self) -> Option<Instant> {
        self.idle_since
    }
}

/// Transitions the connection to active on construction and back to idle on drop,
/// covering the full lifetime of a single in-flight request.
struct RequestGuard(Arc<Mutex<ConnectionState>>);

impl RequestGuard {
    fn new(state: Arc<Mutex<ConnectionState>>) -> Self {
        state.lock().unwrap().transition_to_active();
        Self(state)
    }
}

impl Drop for RequestGuard {
    fn drop(&mut self) {
        self.0.lock().unwrap().transition_to_idle();
    }
}

// ---- Connection -------------------------------------------------------------

/// An HTTP/1.1 connection over a Unix domain socket with instrumented open-connection
/// and duration metrics.
pub(crate) struct UnixConnection {
    inner: http1::SendRequest<HttpBody>,
    state: Arc<Mutex<ConnectionState>>,
    _connection_duration: RecordDurationGuard,
}

impl Unpin for UnixConnection {}

impl UnixConnection {
    pub(crate) fn new(
        sender: http1::SendRequest<HttpBody>,
        metrics: &ConnectionMetrics,
        socket_path: &str,
    ) -> Self {
        let counter_attrs = metrics.connection_attrs_unix(socket_path, Some(STATE_ACTIVE));
        let duration_attrs = metrics.connection_attrs_unix(socket_path, None);
        Self {
            inner: sender,
            state: Arc::new(Mutex::new(ConnectionState::new(
                metrics.counter(),
                counter_attrs,
            ))),
            _connection_duration: metrics
                .duration_histogram()
                .record_duration_on_drop(duration_attrs),
        }
    }

    /// Returns when the connection became idle, used by the pool to apply idle timeout
    /// and max-idle eviction. `None` means a request is currently in flight.
    pub(crate) fn idle_since(&self) -> Option<Instant> {
        self.state.lock().unwrap().idle_since()
    }
}

impl std::fmt::Debug for UnixConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnixConnection").finish_non_exhaustive()
    }
}

impl Service<http::Request<HttpBody>> for UnixConnection {
    type Response = http::Response<hyper::body::Incoming>;
    type Error = hyper::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: http::Request<HttpBody>) -> Self::Future {
        Box::pin(
            self.inner
                .send_request(req)
                .with_guard(RequestGuard::new(self.state.clone())),
        )
    }
}

// ---- Connector --------------------------------------------------------------

/// Establishes HTTP/1.1 connections to a Unix socket identified by a [`PoolKey`].
///
/// Each call connects via [`UnixStream`] and returns a [`UnixConnection`] ready for use.
#[derive(Clone)]
pub(crate) struct UnixConnector {
    exec: TokioExecutor,
    metrics: ConnectionMetrics,
    connect_timeout: Duration,
}

impl UnixConnector {
    pub(crate) fn new(metrics: ConnectionMetrics, connect_timeout: Duration) -> Self {
        Self {
            exec: TokioExecutor::new(),
            metrics,
            connect_timeout,
        }
    }
}

impl Service<PoolKey> for UnixConnector {
    type Response = UnixConnection;
    type Error = HttpClientError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, (_scheme, authority): PoolKey) -> Self::Future {
        let metrics = self.metrics.clone();
        let connect_timeout = self.connect_timeout;

        Box::pin(async move {
            let path = authority_to_path(&authority)?;

            let stream = tokio::time::timeout(connect_timeout, UnixStream::connect(&path))
                .await
                .map_err(|_| HttpClientError::ConnectionTimeout)?
                .map_err(|e| HttpClientError::Transport {
                    source: Box::new(e),
                })?;

            let (sender, conn) = http1::handshake(TokioIo::new(stream))
                .await
                .map_err(|source| HttpClientError::Handshake { source })?;

            tokio::spawn(async move {
                let _ = conn.await;
            });

            Ok(UnixConnection::new(
                sender,
                &metrics,
                path_to_metric_address(&path).as_ref(),
            ))
        })
    }
}

// ---- Pool -------------------------------------------------------------------

/// Creates a [`HostSender`] backed by a Unix-socket HTTP/1.1 connection pool.
///
/// Idle connections are evicted periodically based on `idle_timeout` and `max_idle`.
/// The pool and its eviction task are cleaned up when the sender is dropped.
pub(crate) fn new_sender(
    connector: UnixConnector,
    max_idle: usize,
    idle_timeout: Duration,
    key: PoolKey,
) -> HostSender {
    let cache = Arc::new(Mutex::new(
        pool::cache::builder()
            .executor(connector.exec.clone())
            .build(connector),
    ));
    let drop_guard = spawn_eviction_task(&cache, idle_timeout, move |c, now| {
        let mut idle_count = 0;
        c.retain(|conn| {
            retain_predicate(
                conn.idle_since(),
                idle_timeout,
                now,
                &mut idle_count,
                max_idle,
            )
        });
    });
    Arc::new(move |req, version: ProtocolVersionCell| {
        // Reference drop_guard so it is captured by this move closure and lives
        // as long as the Arc. Without this, it would not be captured and would
        // fire cancel() immediately after new_sender returns.
        let _guard = &drop_guard;
        let mut c = cache.lock().unwrap().clone();
        let k = key.clone();
        Box::pin(async move {
            version.set(http::Version::HTTP_11);
            let mut conn = c.ready().await?.call(k).await?;
            let resp = conn
                .ready()
                .await
                .map_err(|source| HttpClientError::Request { source })?
                .call(req)
                .await
                .map_err(|source| HttpClientError::Request { source })?;
            Ok(resp)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::{Arc, Mutex};

    use apollo_opentelemetry::metrics::Clock;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_metrics_snapshot};
    use axum::Router;
    use axum::routing::get;
    use bytes::Bytes;
    use http::uri::Scheme;
    use http_body_util::{BodyExt as _, Full};
    use opentelemetry::global;
    use opentelemetry_sdk::metrics::{Aggregation, Instrument, StreamBuilder};

    use crate::metrics::{HttpMetrics, STATE_ACTIVE};

    // ---- Hex helper tests ---------------------------------------------------

    /// A path round-trips to and from a hex-encoded authority unchanged.
    #[test]
    fn path_authority_round_trip() {
        let path = Path::new("/var/run/app.sock");
        let authority = path_to_authority(path).expect("encode");
        let decoded = authority_to_path(&authority).expect("decode");
        assert_eq!(decoded, path);
    }

    /// Bytes that aren't valid UTF-8 round-trip identically — Unix paths can hold any bytes.
    #[test]
    fn non_utf8_path_round_trips() {
        let raw = OsString::from_vec(vec![0x2f, 0xff, 0xfe, 0x00, 0x73, 0x6f, 0x63, 0x6b]);
        let path = PathBuf::from(raw);
        let authority = path_to_authority(&path).expect("encode");
        let decoded = authority_to_path(&authority).expect("decode");
        assert_eq!(decoded, path);
    }

    /// A non-hex authority decodes to a typed `InvalidUnixSocketPath` error.
    #[test]
    fn non_hex_authority_returns_invalid_unix_path() {
        let authority = Authority::from_static("not-hex-zz");
        let err = authority_to_path(&authority).expect_err("should fail");
        assert!(matches!(err, HttpClientError::InvalidUnixSocketPath { .. }));
    }

    /// An empty path cannot be encoded as a valid authority.
    #[test]
    fn empty_path_cannot_be_encoded() {
        let path = Path::new("");
        assert!(path_to_authority(path).is_err());
    }

    /// A `host:port` style authority decodes to the path encoded in the host portion;
    /// the port is ignored. Matches how hyperlocal-style URIs (`unix://<hex>:0/`) are
    /// produced and accepted.
    #[test]
    fn authority_with_port_uses_host_only() {
        let with_port = Authority::from_static("2f736f636b:0");
        let decoded = authority_to_path(&with_port).expect("decode");
        assert_eq!(decoded, Path::new("/sock"));
    }

    /// UTF-8 paths render unchanged for the `server.address` metric attribute.
    #[test]
    fn metric_address_is_path_for_utf8() {
        let path = Path::new("/var/run/app.sock");
        assert_eq!(path_to_metric_address(path), "/var/run/app.sock");
    }

    /// Non-UTF-8 paths render as hex so `server.address` never embeds U+FFFD
    /// replacement characters and the attribute uniquely identifies the socket.
    #[test]
    fn metric_address_is_hex_for_non_utf8() {
        let raw = OsString::from_vec(vec![0x2f, 0xff, 0xfe, 0x00, 0x73, 0x6f, 0x63, 0x6b]);
        let path = PathBuf::from(raw);
        assert_eq!(path_to_metric_address(&path), "2ffffe00736f636b");
    }

    // ---- Connection state tests --------------------------------------------

    fn make_counter() -> UpDownCounter<i64> {
        global::meter_provider()
            .meter("test")
            .i64_up_down_counter("test.connections")
            .build()
    }

    fn base_attrs() -> Vec<KeyValue> {
        vec![
            KeyValue::new("server.address", "/sock"),
            KeyValue::new("http.connection.state", STATE_ACTIVE),
        ]
    }

    /// A new Unix connection immediately increments the active counter.
    #[test]
    fn new_connection_is_active() {
        let ctx = TelemetryContext::new();
        let _state = ConnectionState::new(&make_counter(), base_attrs());
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 1
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// `transition_to_idle` moves the connection from active to idle.
    #[test]
    fn transition_to_idle_marks_idle() {
        let ctx = TelemetryContext::new();
        let mut state = ConnectionState::new(&make_counter(), base_attrs());
        state.transition_to_idle();
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 0
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 1
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// `transition_to_active` after idle returns the connection to active.
    #[test]
    fn transition_to_active_after_idle() {
        let ctx = TelemetryContext::new();
        let mut state = ConnectionState::new(&make_counter(), base_attrs());
        state.transition_to_idle();
        state.transition_to_active();
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 1
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 0
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// Calling `transition_to_idle` twice does not double-decrement the active counter.
    #[test]
    fn transition_to_idle_is_idempotent() {
        let ctx = TelemetryContext::new();
        let mut state = ConnectionState::new(&make_counter(), base_attrs());
        state.transition_to_idle();
        state.transition_to_idle();
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 0
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 1
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// Calling `transition_to_active` twice does not double-decrement the idle counter.
    #[test]
    fn transition_to_active_is_idempotent() {
        let ctx = TelemetryContext::new();
        let mut state = ConnectionState::new(&make_counter(), base_attrs());
        state.transition_to_idle();
        state.transition_to_active();
        state.transition_to_active();
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 1
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 0
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// The request guard transitions the connection to idle when dropped, mirroring
    /// what happens when the request future completes or is cancelled.
    #[test]
    fn request_guard_transitions_to_idle_on_drop() {
        let ctx = TelemetryContext::new();
        let state = Arc::new(Mutex::new(ConnectionState::new(
            &make_counter(),
            base_attrs(),
        )));
        state.lock().unwrap().transition_to_idle();
        let guard = RequestGuard::new(state.clone());
        drop(guard);
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 0
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 1
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// Dropping an active connection decrements the active counter.
    #[test]
    fn drop_active_decrements_active() {
        let ctx = TelemetryContext::new();
        let state = ConnectionState::new(&make_counter(), base_attrs());
        drop(state);
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 0
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    /// Dropping an idle connection decrements the idle counter, not the active counter.
    #[test]
    fn drop_idle_decrements_idle() {
        let ctx = TelemetryContext::new();
        let mut state = ConnectionState::new(&make_counter(), base_attrs());
        state.transition_to_idle();
        drop(state);
        assert_metrics_snapshot!(ctx, @r"
        - name: test.connections
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  server.address: /sock
                value: 0
              - attributes:
                  http.connection.state: idle
                  server.address: /sock
                value: 0
            is_monotonic: false
            temporality: Cumulative
        ");
    }

    // ---- Real UnixListener integration tests --------------------------------

    /// A `TelemetryContext` that drops `http.client.connection.duration` so its
    /// non-deterministic wall-clock values don't disturb metric snapshots. The metric
    /// is verified separately via [`assert_metric!`].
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

    fn empty_body() -> HttpBody {
        Full::new(Bytes::new())
            .map_err(|never: std::convert::Infallible| match never {})
            .boxed()
    }

    /// Spawns an axum server bound to a Unix socket inside `tmp_dir`, returning the
    /// socket path. Each test owns its own `tempfile::tempdir`, so the filename is fixed.
    async fn spawn_unix_server(tmp_dir: &Path, router: Router) -> PathBuf {
        let socket_path = tmp_dir.join("test.sock");
        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        socket_path
    }

    fn make_metrics(record_url_scheme: bool) -> ConnectionMetrics {
        let (clock, _mock) = Clock::mock();
        HttpMetrics::new(clock, false, false, record_url_scheme).connection_metrics()
    }

    fn make_request(authority: &Authority) -> http::Request<HttpBody> {
        http::Request::builder()
            .method(http::Method::GET)
            .uri(
                http::Uri::builder()
                    .scheme("unix")
                    .authority(authority.clone())
                    .path_and_query("/")
                    .build()
                    .unwrap(),
            )
            .body(empty_body())
            .unwrap()
    }

    fn make_sender(authority: &Authority, record_url_scheme: bool) -> HostSender {
        let connector = UnixConnector::new(make_metrics(record_url_scheme), Duration::from_secs(5));
        new_sender(
            connector,
            10,
            Duration::from_secs(60),
            (Scheme::try_from("unix").unwrap(), authority.clone()),
        )
    }

    /// Snapshots `http.client.open_connections` after a successful request, masking the
    /// dynamic socket path. The snapshot captures the full attribute set — verifying that
    /// `server.address` carries the decoded path, `network.protocol.version = "1.1"`,
    /// and that `server.port` is **absent** (it would otherwise appear in the snapshot).
    macro_rules! snapshot_open_connections {
        ($ctx:expr, @$snapshot:literal) => {{
            insta::with_settings!({
                filters => [(r"server\.address: .*", "server.address: <path>")]
            }, {
                assert_metrics_snapshot!($ctx, @$snapshot);
            });
        }};
    }

    /// A successful GET over a Unix socket dispatches via `new_sender`, returns the
    /// expected body, and emits `open_connections` with the right attributes (decoded
    /// path as `server.address`, HTTP/1.1, no `server.port`).
    #[tokio::test]
    async fn successful_request_returns_response_and_emits_metrics() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let path = spawn_unix_server(
            tmp.path(),
            Router::new().route("/", get(|| async { "hello" })),
        )
        .await;
        let authority = path_to_authority(&path).expect("encode");

        let sender = make_sender(&authority, false);
        let resp = sender(
            make_request(&authority),
            ProtocolVersionCell::new(http::Version::HTTP_11),
        )
        .await
        .expect("request ok");
        let body = resp.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"hello");

        snapshot_open_connections!(ctx, @r#"
        - name: http.client.open_connections
          description: Number of open connections in the HTTP client pool
          unit: "{connection}"
          data:
            type: Sum
            data_points:
              - attributes:
                  http.connection.state: active
                  network.protocol.version: "1.1"
                  server.address: <path>
                value: 0
              - attributes:
                  http.connection.state: idle
                  network.protocol.version: "1.1"
                  server.address: <path>
                value: 1
            is_monotonic: false
            temporality: Cumulative
        "#);
    }

    /// `url.scheme = "unix"` is added as a metric attribute when the opt-in flag is on.
    #[tokio::test]
    async fn url_scheme_attr_present_when_enabled() {
        let ctx = TelemetryContext::new();
        let tmp = tempfile::tempdir().unwrap();
        let path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "ok" }))).await;
        let authority = path_to_authority(&path).expect("encode");

        let sender = make_sender(&authority, true);
        sender(
            make_request(&authority),
            ProtocolVersionCell::new(http::Version::HTTP_11),
        )
        .await
        .expect("request ok")
        .into_body()
        .collect()
        .await
        .unwrap();

        assert_metric!(ctx, "http.client.open_connections", "url.scheme" = "unix");
    }

    /// Two sequential requests to the same socket reuse a single pooled connection —
    /// only one connection ends up in the idle state.
    #[tokio::test]
    async fn pool_reuses_connection_for_same_path() {
        let ctx = integration_context();
        let tmp = tempfile::tempdir().unwrap();
        let path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "ok" }))).await;
        let authority = path_to_authority(&path).expect("encode");

        let sender = make_sender(&authority, false);
        for _ in 0..2 {
            let resp = sender(
                make_request(&authority),
                ProtocolVersionCell::new(http::Version::HTTP_11),
            )
            .await
            .expect("request ok");
            resp.into_body().collect().await.unwrap();
        }

        // Exactly one idle connection — pool reused for the second request.
        assert_metric!(
            ctx,
            "http.client.open_connections",
            value: 1,
            "http.connection.state" = "idle"
        );
        assert_metric!(
            ctx,
            "http.client.open_connections",
            value: 0,
            "http.connection.state" = "active"
        );
    }

    /// Connecting to a non-existent socket path returns a typed transport error and
    /// never increments the connection counter.
    #[tokio::test]
    async fn connection_refused_returns_transport_error() {
        let ctx = TelemetryContext::new();
        let tmp = tempfile::tempdir().unwrap();
        let missing_path = tmp.path().join("does-not-exist.sock");
        let authority = path_to_authority(&missing_path).expect("encode");

        let sender = make_sender(&authority, false);
        let err = sender(
            make_request(&authority),
            ProtocolVersionCell::new(http::Version::HTTP_11),
        )
        .await
        .expect_err("should fail");
        assert!(matches!(err, HttpClientError::Transport { .. }));

        // No connection was established, so open_connections must not be recorded.
        let metrics = ctx.metrics();
        let names: Vec<&str> = metrics
            .iter()
            .flat_map(|rm| rm.scope_metrics())
            .flat_map(|sm| sm.metrics())
            .map(|m| m.name())
            .collect();
        assert!(
            !names.contains(&"http.client.open_connections"),
            "open_connections should not be recorded when connect fails"
        );
    }

    /// `http.client.connection.duration` is recorded on every successfully established
    /// Unix connection.
    #[tokio::test]
    async fn connection_duration_is_recorded() {
        let ctx = TelemetryContext::new();
        let tmp = tempfile::tempdir().unwrap();
        let path =
            spawn_unix_server(tmp.path(), Router::new().route("/", get(|| async { "ok" }))).await;
        let authority = path_to_authority(&path).expect("encode");

        let sender = make_sender(&authority, false);
        let resp = sender(
            make_request(&authority),
            ProtocolVersionCell::new(http::Version::HTTP_11),
        )
        .await
        .expect("request ok");
        resp.into_body().collect().await.unwrap();
        // Drop the sender so idle pooled connections are freed and the duration histogram fires.
        drop(sender);

        assert_metric!(ctx, "http.client.connection.duration");
    }

    /// Spawns a raw Unix listener that immediately closes each accepted connection,
    /// modelling a server that drops the request before responding.
    async fn spawn_unix_drop_server(tmp_dir: &Path) -> PathBuf {
        let socket_path = tmp_dir.join("test.sock");
        let listener = tokio::net::UnixListener::bind(&socket_path).unwrap();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                drop(socket);
            }
        });
        socket_path
    }

    /// When the server accepts the connection then closes it before responding, the
    /// dispatcher returns a `Request` error rather than `Transport`.
    #[tokio::test]
    async fn server_closes_before_response_returns_request_error() {
        let _ctx = TelemetryContext::new();
        let tmp = tempfile::tempdir().unwrap();
        let path = spawn_unix_drop_server(tmp.path()).await;
        let authority = path_to_authority(&path).expect("encode");

        let sender = make_sender(&authority, false);
        let err = sender(
            make_request(&authority),
            ProtocolVersionCell::new(http::Version::HTTP_11),
        )
        .await
        .expect_err("should fail");
        assert!(matches!(err, HttpClientError::Request { .. }));
    }
}
