//! Fault-injection unit tests for the H2 and H1 connection pools.
//!
//! Tests run entirely in-process using turmoil's virtual network and clock —
//! no external dependencies, no real sockets, no real sleeping.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http::Version;
use http_body_util::{BodyExt as _, Empty};
use hyper::body::Incoming;
use hyper::client::conn::{http1, http2};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use tower::BoxError;

use apollo_opentelemetry::metrics::Clock;

use crate::metrics::HttpMetrics;
use crate::protocol::h1::H1Connection;
use crate::protocol::h2::H2Connection;
use crate::protocol::{HttpBody, Origin, ProtocolVersionCell};

// ---- Shared helpers ---------------------------------------------------------

fn make_origin() -> Origin {
    Origin {
        scheme: http::uri::Scheme::HTTP,
        authority: http::uri::Authority::from_static("server:80"),
    }
}

fn make_metrics() -> crate::metrics::ConnectionMetrics {
    // A mock clock ensures zero elapsed time in the OTel histograms.
    let (clock, _mock) = Clock::mock();
    HttpMetrics::new(clock, false, false, false).connection_metrics()
}

fn empty_body() -> HttpBody {
    Empty::<Bytes>::new()
        .map_err(|e: Infallible| match e {})
        .boxed()
}

fn get_request() -> http::Request<HttpBody> {
    http::Request::builder()
        .method(http::Method::GET)
        .uri("http://server:80/")
        .body(empty_body())
        .unwrap()
}

/// Builds a turmoil simulator with zero virtual link latency so that H2/H1
/// handshake round trips consume no virtual time. This prevents keep-alive
/// timers from firing before the first request completes.
fn build_sim() -> turmoil::Sim<'static> {
    turmoil::Builder::new()
        .min_message_latency(Duration::ZERO)
        .max_message_latency(Duration::ZERO)
        .build()
}

async fn drain(resp: http::Response<Incoming>) {
    resp.into_body().collect().await.unwrap();
}

// ---- TurmoilH2Connector -----------------------------------------------------

/// Connects to "server:80" via turmoil's virtual TCP, performs the H2
/// handshake, and returns a ready [`H2Connection`].
///
/// Keep-alive is disabled by default. Call [`with_keep_alive`](Self::with_keep_alive)
/// when a test needs to detect a partitioned network quickly in virtual time.
#[derive(Clone)]
struct TurmoilH2Connector {
    metrics: crate::metrics::ConnectionMetrics,
    /// Keep-alive (interval, timeout). `None` means keep-alive is disabled.
    keep_alive: Option<(Duration, Duration)>,
}

impl TurmoilH2Connector {
    fn new(metrics: crate::metrics::ConnectionMetrics) -> Self {
        Self {
            metrics,
            keep_alive: None,
        }
    }

    fn with_keep_alive(mut self, interval: Duration, timeout: Duration) -> Self {
        self.keep_alive = Some((interval, timeout));
        self
    }
}

impl tower::Service<()> for TurmoilH2Connector {
    type Response = H2Connection;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<H2Connection, BoxError>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), BoxError>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, (): ()) -> Self::Future {
        let metrics = self.metrics.clone();
        let origin = make_origin();
        let keep_alive = self.keep_alive;
        Box::pin(async move {
            let stream = turmoil::net::TcpStream::connect("server:80")
                .await
                .map_err(BoxError::from)?;
            let io = TokioIo::new(stream);
            let mut builder = http2::Builder::new(TokioExecutor::new());
            builder.timer(TokioTimer::new());
            if let Some((interval, timeout)) = keep_alive {
                builder
                    .keep_alive_interval(interval)
                    .keep_alive_timeout(timeout)
                    .keep_alive_while_idle(true);
            }
            let (sender, conn) = builder
                .handshake::<_, HttpBody>(io)
                .await
                .map_err(BoxError::from)?;
            tokio::spawn(async move {
                if let Err(e) = conn.await {
                    log::debug!(error:% = e; "H2 turmoil connection driver exited");
                }
            });
            let attrs = metrics.connection_attrs(Some(Version::HTTP_2), &origin);
            Ok(H2Connection::new(sender, &metrics, attrs))
        })
    }
}

// ---- TurmoilH1Connector -----------------------------------------------------

/// Connects to the given [`Origin`] via turmoil's virtual TCP, performs the H1
/// handshake, and returns a ready [`H1Connection`].
#[derive(Clone)]
struct TurmoilH1Connector {
    metrics: crate::metrics::ConnectionMetrics,
}

impl TurmoilH1Connector {
    fn new(metrics: crate::metrics::ConnectionMetrics) -> Self {
        Self { metrics }
    }
}

impl tower::Service<Origin> for TurmoilH1Connector {
    type Response = H1Connection;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<H1Connection, BoxError>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), BoxError>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, origin: Origin) -> Self::Future {
        let metrics = self.metrics.clone();
        Box::pin(async move {
            let addr = format!("{}:80", origin.authority.host());
            let stream = turmoil::net::TcpStream::connect(addr.as_str())
                .await
                .map_err(BoxError::from)?;
            let io = TokioIo::new(stream);
            let (sender, conn) = http1::Builder::new()
                .handshake::<_, HttpBody>(io)
                .await
                .map_err(BoxError::from)?;
            tokio::spawn(async move {
                if let Err(e) = conn.await {
                    log::debug!(error:% = e; "H1 turmoil connection driver exited");
                }
            });
            let attrs = metrics.connection_attrs(Some(Version::HTTP_11), &origin);
            Ok(H1Connection::new(sender, &metrics, attrs))
        })
    }
}

// ---- H2 server helpers -------------------------------------------------------

/// Spawns a turmoil host that accepts H2 connections and serves every request
/// with an empty 200 response. The host loops indefinitely; turmoil tears it
/// down when the simulation ends (all client tasks complete).
///
/// `conn_count` is incremented once per accepted TCP connection so callers can
/// verify how many connections were established.
fn spawn_h2_server(sim: &mut turmoil::Sim, conn_count: Arc<AtomicUsize>) {
    sim.host("server", move || {
        let conn_count = conn_count.clone();
        async move {
            let listener = turmoil::net::TcpListener::bind("0.0.0.0:80").await?;
            loop {
                let (stream, _) = listener.accept().await?;
                conn_count.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let svc = hyper::service::service_fn(|_req: http::Request<Incoming>| async {
                        Ok::<_, Infallible>(http::Response::new(Empty::<Bytes>::new()))
                    });
                    hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                        .timer(TokioTimer::new())
                        .serve_connection(TokioIo::new(stream), svc)
                        .await
                        .ok();
                });
            }
        }
    });
}

/// Like [`spawn_h2_server`] but closes each connection after the first request
/// by sending a GOAWAY frame. Used in tests that need a single-request server.
fn spawn_h2_server_one_request(sim: &mut turmoil::Sim, conn_count: Arc<AtomicUsize>) {
    sim.host("server", move || {
        let conn_count = conn_count.clone();
        async move {
            let listener = turmoil::net::TcpListener::bind("0.0.0.0:80").await?;
            loop {
                let (stream, _) = listener.accept().await?;
                conn_count.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
                    let done_tx = Arc::new(Mutex::new(Some(done_tx)));

                    let svc = hyper::service::service_fn(move |_: http::Request<Incoming>| {
                        // Signal that the first request has been received.
                        if let Some(tx) = done_tx.lock().unwrap().take() {
                            let _ = tx.send(());
                        }
                        async { Ok::<_, Infallible>(http::Response::new(Empty::<Bytes>::new())) }
                    });

                    let conn = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                        .timer(TokioTimer::new())
                        .serve_connection(TokioIo::new(stream), svc);
                    tokio::pin!(conn);

                    // Phase 1: drive until the first request is served or the connection
                    // closes on its own.
                    let need_graceful = tokio::select! {
                        result = &mut conn => { result.ok(); false }
                        Ok(()) = done_rx => true
                    };

                    // Phase 2: initiate graceful shutdown so the GOAWAY frame is sent
                    // and the pending response is flushed before the TCP connection closes.
                    if need_graceful {
                        conn.as_mut().graceful_shutdown();
                        tokio::select! { result = &mut conn => { result.ok(); } }
                    }
                });
            }
        }
    });
}

// ---- H1 server helper -------------------------------------------------------

/// Spawns a turmoil host that accepts H1 connections and responds with
/// `Connection: close` so hyper closes the TCP connection after each response.
/// This lets the client's conn driver detect the close immediately.
///
/// `conn_count` is incremented once per accepted TCP connection.
fn spawn_h1_server_close_after_response(sim: &mut turmoil::Sim, conn_count: Arc<AtomicUsize>) {
    sim.host("server", move || {
        let conn_count = conn_count.clone();
        async move {
            let listener = turmoil::net::TcpListener::bind("0.0.0.0:80").await?;
            loop {
                let (stream, _) = listener.accept().await?;
                conn_count.fetch_add(1, Ordering::Relaxed);
                tokio::spawn(async move {
                    let svc = hyper::service::service_fn(|_req: http::Request<Incoming>| async {
                        Ok::<_, Infallible>(
                            http::Response::builder()
                                .header(http::header::CONNECTION, "close")
                                .body(Empty::<Bytes>::new())
                                .unwrap(),
                        )
                    });
                    hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), svc)
                        .await
                        .ok();
                });
            }
        }
    });
}

// ---- Tests ------------------------------------------------------------------

/// After the remote closes an H2 connection the pool must reconnect on the
/// next request rather than returning a `ChannelClosed` error.
///
/// Ignored until the companion reconnect fix lands. The server sends GOAWAY
/// after the first request; the second request must establish a new connection
/// and succeed.
#[test]
#[ignore = "H2 pool does not yet reconnect after a remote connection drop"]
fn h2_pool_reconnects_after_connection_drop() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let mut sim = build_sim();

    spawn_h2_server_one_request(&mut sim, conn_count.clone());

    sim.client("client", async move {
        let metrics = make_metrics();
        let connector = TurmoilH2Connector::new(metrics.clone());
        let sender = super::h2::new_sender(connector, Duration::from_secs(60), (), |_| {}, None);

        // Request #1: establishes the connection.
        let resp1 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("first request must succeed");
        drain(resp1).await;

        // Yield to let the server's GOAWAY propagate and hyper's conn driver detect
        // the closure before attempting the second request.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }

        // Request #2: the connection was closed by the server. The pool must
        // reconnect rather than returning an error.
        //
        // EXPECTED: fails before the companion fix; passes after.
        let resp2 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("second request must succeed after pool reconnects");
        drain(resp2).await;

        Ok(())
    });

    sim.run().unwrap();
}

/// After a network partition kills the H2 connection, multiple failed requests
/// during the outage must not prevent eventual recovery once the network is repaired.
///
/// When `poll_ready` returns `ChannelClosed` the pool evicts the broken entry
/// immediately. Subsequent requests during the partition attempt reconnection and
/// fail (connect fails). Once the partition is lifted the next request establishes a
/// fresh connection and succeeds.
///
/// This test passes from day one — it exercises the pool's error-detection path
/// independently of the reconnect fix. Short keep-alive (25ms + 25ms) is used so
/// the partition is detected quickly in virtual time.
#[test]
fn h2_recovers_after_partition_and_repair() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let mut sim = build_sim();

    // Standard server — stays up throughout so the reconnect at the end can succeed.
    spawn_h2_server(&mut sim, conn_count.clone());

    sim.client("client", async move {
        let idle_timeout = Duration::from_millis(200);
        let metrics = make_metrics();
        // Short keep-alive so a network partition is detected quickly in virtual time.
        let connector = TurmoilH2Connector::new(metrics.clone())
            .with_keep_alive(Duration::from_millis(25), Duration::from_millis(25));
        let sender = super::h2::new_sender(connector, idle_timeout, (), |_| {}, None);

        // Request #1: establishes the connection.
        let resp1 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("first request must succeed");
        drain(resp1).await;

        // Partition the network: all new packets between client and server are dropped.
        // The keep-alive detects the dead connection within ~50ms of virtual time.
        turmoil::partition("client", "server");

        // Advance past the keep-alive timeout so the H2 conn driver exits and the
        // sender becomes broken. Extra yields let the conn driver process the timer
        // wakeups before we attempt further requests.
        tokio::time::advance(Duration::from_millis(60)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }

        // Make several requests during the outage. Each one fails — the broken entry
        // is evicted on the first ChannelClosed and later attempts fail to connect.
        for _ in 0..10 {
            tokio::time::advance(Duration::from_millis(10)).await;
            for _ in 0..5 {
                tokio::task::yield_now().await;
            }
            let _ = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2)).await;
        }

        // Repair the network so a fresh connection can be established.
        turmoil::repair("client", "server");

        // Give the runtime a moment to process the repair before reconnecting.
        tokio::time::advance(Duration::from_millis(60)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }

        // Pool is empty (broken entry was evicted); a new connection must be made.
        let resp = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("request must succeed after partition repair");
        drain(resp).await;

        Ok(())
    });

    sim.run().unwrap();
}

/// After the remote drops an H1 connection the pool evicts the broken entry,
/// and the next request establishes a new connection and succeeds.
///
/// Unlike the H2 pool (which uses a singleton), the H1 pool detects broken
/// connections via `poll_ready` and discards them — so this test passes from day one.
#[test]
fn h1_pool_reconnects_after_connection_drop() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let mut sim = build_sim();

    // Server responds with `Connection: close` on every request so hyper closes
    // the TCP connection after each response.
    spawn_h1_server_close_after_response(&mut sim, conn_count.clone());

    sim.client("client", async move {
        let idle_timeout = Duration::from_secs(60);
        let max_idle = 5;
        let metrics = make_metrics();
        let origin = make_origin();
        let connector = TurmoilH1Connector::new(metrics.clone());
        let sender = super::h1::new_sender(
            connector,
            max_idle,
            idle_timeout,
            origin.clone(),
            |_| {},
            None,
        );

        // Request #1: establishes the connection. The server responds with
        // `Connection: close` so the TCP connection closes after the response.
        let resp1 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_11))
            .await
            .expect("first request must succeed");
        drain(resp1).await;

        // Yield so hyper's H1 conn driver has a chance to read the TCP EOF and
        // mark the sender as broken before the next request.
        for _ in 0..10 {
            tokio::task::yield_now().await;
        }

        // Request #2: the cached connection may be detected as broken.
        // Ignore the result — the pool evicts the broken entry when poll_ready fails.
        let _ = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_11)).await;

        // Request #3: the broken connection has been evicted; the pool establishes
        // a new one. This must always succeed.
        let resp3 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_11))
            .await
            .expect("H1 pool must reconnect after connection drop");
        drain(resp3).await;

        Ok(())
    });

    sim.run().unwrap();
}

/// An H2 connection that has been idle longer than `idle_timeout` must be evicted
/// from the pool. The next request then establishes a fresh connection.
#[test]
fn h2_idle_connection_evicted_after_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let mut sim = build_sim();

    spawn_h2_server(&mut sim, conn_count.clone());

    let conn_count_check = conn_count.clone();
    sim.client("client", async move {
        let idle_timeout = Duration::from_millis(100);
        let metrics = make_metrics();
        let connector = TurmoilH2Connector::new(metrics.clone());
        let sender = super::h2::new_sender(connector, idle_timeout, (), |_| {}, None);

        // Request #1: establishes connection #1. After this the connection is idle.
        let resp1 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("first request must succeed");
        drain(resp1).await;

        assert_eq!(
            conn_count_check.load(Ordering::Relaxed),
            1,
            "one connection after first request"
        );

        // Advance virtual time by 3× the idle_timeout. The eviction task runs every
        // idle_timeout interval; advancing 3× ensures at least one interval elapses
        // entirely after the connection became idle, regardless of any H2-internal
        // timer that may have advanced the virtual clock during connection setup.
        // Extra yields let the eviction task and H2 conn driver process the timer
        // wakeups before the second request.
        tokio::time::advance(idle_timeout * 3).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }

        // Request #2: the pool is now empty (eviction fired), so a new connection
        // must be established.
        let resp2 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("second request must succeed via new connection");
        drain(resp2).await;

        assert_eq!(
            conn_count_check.load(Ordering::Relaxed),
            2,
            "a second connection must have been established after idle eviction"
        );

        Ok(())
    });

    sim.run().unwrap();
}

/// An H2 connection that has been idle for less than `idle_timeout` must be
/// retained and reused for the next request.
#[test]
fn h2_idle_connection_retained_before_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let mut sim = build_sim();

    spawn_h2_server(&mut sim, conn_count.clone());

    let conn_count_check = conn_count.clone();
    sim.client("client", async move {
        let idle_timeout = Duration::from_millis(200);
        let metrics = make_metrics();
        let connector = TurmoilH2Connector::new(metrics.clone());
        let sender = super::h2::new_sender(connector, idle_timeout, (), |_| {}, None);

        // Request #1: establishes connection #1.
        let resp1 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("first request must succeed");
        drain(resp1).await;

        // Advance virtual time to just under idle_timeout. The eviction task fires
        // at t=200ms but the connection is not yet stale at t=190ms.
        tokio::time::advance(idle_timeout - Duration::from_millis(10)).await;

        // Request #2: the connection must be reused (not a new one).
        let resp2 = sender(get_request(), ProtocolVersionCell::new(Version::HTTP_2))
            .await
            .expect("second request must succeed via retained connection");
        drain(resp2).await;

        assert_eq!(
            conn_count_check.load(Ordering::Relaxed),
            1,
            "connection must be reused when idle time has not exceeded the timeout"
        );

        Ok(())
    });

    sim.run().unwrap();
}
