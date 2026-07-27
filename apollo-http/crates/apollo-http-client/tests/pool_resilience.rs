//! Integration tests for connection pool resilience: idle eviction and mid-request drops.
//!
//! Idle-eviction scenarios use `#[tokio::test(start_paused = true)]` so the virtual
//! clock can be advanced without real sleeps.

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

    // Sleep past idle_timeout. With `start_paused = true`, tokio auto-advances the
    // clock to each pending timer in sequence: at t=100ms the eviction task fires and
    // evicts the connection, then at t=200ms the sleep completes.
    tokio::time::sleep(Duration::from_millis(200)).await;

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

    // Sleep past pool_idle_timeout. With `start_paused = true`, tokio auto-advances
    // the clock to each pending timer in sequence: at t=100ms the eviction task fires
    // and evicts the connection, then at t=200ms the sleep completes.
    tokio::time::sleep(Duration::from_millis(200)).await;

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

/// Serves the first request normally over a keep-alive connection, then drops the
/// TCP socket after receiving the second request's headers (before sending any response).
///
/// The drop fires only after the client writes the request headers, so `poll_ready`
/// always passes before the connection dies.
async fn spawn_h1_server_drop_mid_second_request(conn_count: Arc<AtomicUsize>) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let global_req_count = Arc::new(AtomicUsize::new(0));
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            conn_count.fetch_add(1, Ordering::Relaxed);
            let global_req_count = global_req_count.clone();
            tokio::spawn(async move {
                let (abort_tx, abort_rx) = tokio::sync::oneshot::channel::<()>();
                let abort_tx = Arc::new(Mutex::new(Some(abort_tx)));
                let svc = hyper::service::service_fn(move |_: http::Request<Incoming>| {
                    let n = global_req_count.fetch_add(1, Ordering::Relaxed);
                    let abort_tx = abort_tx.clone();
                    async move {
                        match n {
                            0 => Ok::<_, Infallible>(http::Response::new(Empty::<Bytes>::new())),
                            1 => {
                                // Second request: signal connection drop, then never respond.
                                if let Some(tx) = abort_tx.lock().unwrap().take() {
                                    let _ = tx.send(());
                                }
                                std::future::pending().await
                            }
                            _ => Ok(http::Response::new(Empty::<Bytes>::new())),
                        }
                    }
                });
                let conn = http1::Builder::new().serve_connection(TokioIo::new(stream), svc);
                tokio::pin!(conn);
                tokio::select! {
                    _ = &mut conn => {}
                    Ok(()) = abort_rx => {}
                }
            });
        }
    });
    addr
}

/// The server drops the TCP socket after receiving the second request's headers.
/// `poll_ready` returns ready (the connection is alive at that point), then `call` fails
/// after the headers reach the server.
///
/// The pool only evicts connections when `poll_ready` fails. Because `call` failed
/// instead, the broken connection returns to the pool. Request #3 hits it on `poll_ready`,
/// which evicts it. Two errors precede the reconnect on request #4.
///
/// Retrying after a `call` failure is unsafe for non-idempotent requests — the headers
/// already reached the server. A follow-up change will make the `poll_ready` failure on
/// request #3 retry transparently.
#[tokio::test]
async fn h1_connection_drop_mid_request_propagates_error() {
    let conn_count = Arc::new(AtomicUsize::new(0));
    let addr = spawn_h1_server_drop_mid_second_request(conn_count.clone()).await;

    let config = parse_config("{}");
    let client = new_client(&config);

    // Request #1: establishes a keep-alive connection (no Connection: close).
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("request 1 ok");
    resp.into_body().collect().await.unwrap();

    // Request #2: poll_ready passes (connection alive at this point), then call fails
    // when the server drops the socket after receiving the headers.
    client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect_err("server drop after headers must fail the call");

    // The pool received the broken connection back (call failure does not mark it closed).
    // Request #3 hits it on poll_ready, which fails and evicts the slot.
    client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect_err("stale slot from call failure must fail on poll_ready");

    // Request #4: pool clean, fresh connection established, must succeed.
    let resp = client
        .clone()
        .oneshot(get_request(addr))
        .await
        .expect("H1 pool must reconnect after eviction");
    resp.into_body().collect().await.unwrap();

    assert_eq!(
        conn_count.load(Ordering::Relaxed),
        2,
        "exactly two connections: one for requests 1+2, one after reconnect"
    );
}
