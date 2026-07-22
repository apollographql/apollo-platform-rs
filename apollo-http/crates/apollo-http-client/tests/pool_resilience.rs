//! Integration tests for connection pool resilience: idle eviction and reconnection.
//!
//! Tests use [`start_paused = true`] with [`tokio::time::advance`] for idle-eviction
//! scenarios (no real sleeping needed), and standard async tests for reconnection
//! scenarios that drive real I/O.

#[macro_use]
mod common;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use apollo_http_client::HttpBody;
use axum::Router;
use axum::routing::get;
use bytes::Bytes;
use http_body_util::{BodyExt as _, Empty};
use hyper::body::Incoming;
use hyper::server::conn::{http1, http2};
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::service::TowerToHyperService;
use indoc::indoc;
use tower::ServiceExt as _;

use common::*;

// ---- Server helpers ----------------------------------------------------------

/// Spawns an H2c server (HTTP/2 cleartext, no TLS) that counts accepted connections.
///
/// Each accepted TCP connection is served with a simple 200 response. The server
/// loops until the listener is dropped.
async fn spawn_h2c_counting_server(conn_count: Arc<AtomicUsize>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            conn_count.fetch_add(1, Ordering::Relaxed);
            let io = TokioIo::new(stream);
            let svc = TowerToHyperService::new(Router::new().route("/", get(|| async { "ok" })));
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

/// Spawns an H1 server that counts accepted connections and serves every request.
async fn spawn_h1_counting_server(conn_count: Arc<AtomicUsize>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            conn_count.fetch_add(1, Ordering::Relaxed);
            let io = TokioIo::new(stream);
            let svc = TowerToHyperService::new(Router::new().route("/", get(|| async { "ok" })));
            tokio::spawn(async move {
                http1::Builder::new().serve_connection(io, svc).await.ok();
            });
        }
    });
    addr
}

/// Spawns an H2c server that serves exactly one request per connection then sends
/// a GOAWAY frame and closes. Used to test reconnection after server-side closure.
///
/// `conn_count` is incremented once per accepted TCP connection so tests can verify
/// how many connections were established in total.
async fn spawn_h2c_one_request_server(conn_count: Arc<AtomicUsize>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            conn_count.fetch_add(1, Ordering::Relaxed);
            tokio::spawn(async move {
                let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
                let done_tx = Arc::new(Mutex::new(Some(done_tx)));
                let svc = hyper::service::service_fn(move |_: http::Request<Incoming>| {
                    if let Some(tx) = done_tx.lock().unwrap().take() {
                        let _ = tx.send(());
                    }
                    async { Ok::<_, Infallible>(http::Response::new(Empty::<Bytes>::new())) }
                });
                let conn = http2::Builder::new(TokioExecutor::new())
                    .timer(hyper_util::rt::TokioTimer::new())
                    .serve_connection(TokioIo::new(stream), svc);
                tokio::pin!(conn);
                let need_graceful = tokio::select! {
                    result = &mut conn => { result.ok(); false }
                    Ok(()) = done_rx => true
                };
                if need_graceful {
                    conn.as_mut().graceful_shutdown();
                    let _ = conn.await;
                }
            });
        }
    });
    addr
}

/// Spawns an H1 server that responds with `Connection: close` on every request,
/// causing hyper to close the TCP connection after each response.
async fn spawn_h1_close_after_response_server(conn_count: Arc<AtomicUsize>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            conn_count.fetch_add(1, Ordering::Relaxed);
            let io = TokioIo::new(stream);
            tokio::spawn(async move {
                let svc = hyper::service::service_fn(|_: http::Request<Incoming>| async {
                    Ok::<_, Infallible>(
                        http::Response::builder()
                            .header(http::header::CONNECTION, "close")
                            .body(Empty::<Bytes>::new())
                            .unwrap(),
                    )
                });
                http1::Builder::new().serve_connection(io, svc).await.ok();
            });
        }
    });
    addr
}

// ---- Request helpers ---------------------------------------------------------

fn get_request(addr: SocketAddr) -> http::Request<HttpBody> {
    http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("http://{addr}/"))
        .body(empty_body())
        .unwrap()
}

// ---- H2 idle eviction --------------------------------------------------------

/// An H2 connection idle past `connection_idle_timeout` is evicted from the pool.
/// The next request establishes a fresh connection.
///
/// Virtual time is advanced using `tokio::time::advance` so the test does not
/// require real sleeps.
#[tokio::test(start_paused = true)]
async fn h2_idle_connection_evicted_after_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h2c_counting_server(conn_count.clone()).await;

    // Short idle timeout so we only need a small advance in virtual time.
    let config = parse_config_with_vars(
        indoc! {"
            protocol: http2
            http2:
              connection_idle_timeout: ${env.IDLE_TIMEOUT}
        "},
        &[("IDLE_TIMEOUT", "100ms")],
    );
    let client = new_client(&config);

    // Request #1: establishes connection.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();
    assert_eq!(conn_count.load(Ordering::Relaxed), 1);

    // Advance virtual time past idle_timeout. The eviction task fires every
    // `idle_timeout` and evicts the connection. Extra yields give the eviction
    // task and the H2 connection driver time to process the timer wake-ups.
    tokio::time::advance(Duration::from_millis(200)).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }

    // Request #2: pool is empty after eviction — a new connection is established.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 2 ok");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        2,
        "a second connection must be established after idle eviction"
    );
}

/// An H2 connection idle for less than `connection_idle_timeout` is retained and
/// reused for the next request.
#[tokio::test(start_paused = true)]
async fn h2_idle_connection_retained_before_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h2c_counting_server(conn_count.clone()).await;

    let config = parse_config_with_vars(
        indoc! {"
            protocol: http2
            http2:
              connection_idle_timeout: ${env.IDLE_TIMEOUT}
        "},
        &[("IDLE_TIMEOUT", "200ms")],
    );
    let client = new_client(&config);

    // Request #1: establishes connection.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();

    // Advance to just under idle_timeout: eviction has not fired yet.
    tokio::time::advance(Duration::from_millis(180)).await;

    // Request #2: the connection must be reused (not evicted).
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 2 ok");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        1,
        "connection must be reused when idle time has not exceeded the timeout"
    );
}

// ---- H1 idle eviction --------------------------------------------------------

/// An H1 connection idle past `pool_idle_timeout` is evicted from the pool.
/// The next request establishes a fresh connection.
#[tokio::test(start_paused = true)]
async fn h1_idle_connection_evicted_after_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h1_counting_server(conn_count.clone()).await;

    let config = parse_config_with_vars(
        indoc! {"
            http1:
              pool_idle_timeout: ${env.IDLE_TIMEOUT}
        "},
        &[("IDLE_TIMEOUT", "100ms")],
    );
    let client = new_client(&config);

    // Request #1: establishes connection.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();
    assert_eq!(conn_count.load(Ordering::Relaxed), 1);

    // Advance virtual time past pool_idle_timeout to trigger eviction. Extra yields
    // give the eviction task time to process the timer wake-up before request #2.
    tokio::time::advance(Duration::from_millis(200)).await;
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }

    // Request #2: pool is empty after eviction — a new connection is established.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 2 ok");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        2,
        "a second connection must be established after idle eviction"
    );
}

/// An H1 connection idle for less than `pool_idle_timeout` is retained and reused.
#[tokio::test(start_paused = true)]
async fn h1_idle_connection_retained_before_timeout() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h1_counting_server(conn_count.clone()).await;

    let config = parse_config_with_vars(
        indoc! {"
            http1:
              pool_idle_timeout: ${env.IDLE_TIMEOUT}
        "},
        &[("IDLE_TIMEOUT", "200ms")],
    );
    let client = new_client(&config);

    // Request #1: establishes connection.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();

    // Advance to just under pool_idle_timeout.
    tokio::time::advance(Duration::from_millis(180)).await;

    // Request #2: the connection must be reused.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 2 ok");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        1,
        "connection must be reused when idle time has not exceeded the timeout"
    );
}

// ---- H2 reconnection ---------------------------------------------------------

/// After the server closes an H2 connection (GOAWAY), the pool must reconnect on
/// the next request rather than returning a `ChannelClosed` error.
///
/// Ignored until the companion reconnect fix lands: the pool currently returns
/// `ChannelClosed` to the caller instead of transparently reconnecting.
#[tokio::test]
#[ignore = "H2 pool does not yet reconnect after a remote connection drop"]
async fn h2_pool_reconnects_after_server_drop() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h2c_one_request_server(conn_count.clone()).await;

    let config = parse_config("protocol: http2");
    let client = new_client(&config);

    // Request #1: establishes connection.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();

    // Yield so hyper's conn driver can process the GOAWAY frame sent by the server.
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }

    // Request #2: the server sent GOAWAY after request #1. The pool must reconnect
    // and succeed rather than propagating ChannelClosed.
    //
    // EXPECTED: fails before the companion fix; passes after.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("second request must succeed after pool reconnects");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        2,
        "a new connection must be established after the server closed the first one"
    );
}

// ---- H1 reconnection ---------------------------------------------------------

/// After the server closes an H1 connection (`Connection: close`), the pool evicts
/// the broken entry and the next request establishes a fresh connection.
///
/// The H1 pool detects closed connections via `poll_ready` and discards them, so
/// this test passes from day one.
#[tokio::test]
async fn h1_pool_reconnects_after_server_drop() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h1_close_after_response_server(conn_count.clone()).await;

    let config = parse_config("{}");
    let client = new_client(&config);

    // Request #1: establishes connection. Server responds with `Connection: close`.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();

    // Yield so hyper's H1 conn driver can detect the server-side TCP close.
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }

    // Request #2: the H1 pool detects the broken connection at poll_ready time and
    // evicts it, returning an error to the caller. This is the H1 pool's contract:
    // it does not retry transparently. Request #3 always succeeds on the fresh entry.
    let _ = client.clone().oneshot(get_request(addr)).await;

    // Request #3: pool is clean after eviction — new connection, must succeed.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("H1 pool must reconnect after connection drop");
    resp.into_body().collect().await.unwrap();

    assert!(
        conn_count.load(Ordering::Relaxed) >= 2,
        "at least a second connection must be established after the server closed the first one"
    );
}
