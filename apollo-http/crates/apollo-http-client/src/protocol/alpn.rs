use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use apollo_opentelemetry::metrics::UpDownCounterExt;
use hyper::client::conn::{http1, http2};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::pool;
use hyper_util::client::pool::singleton::Singleton;
use hyper_util::rt::{TokioExecutor, TokioTimer};
use tower::ServiceExt as _;
use tower::{BoxError, Service};

use super::h1::{H1Connection, H1Connector};
use super::h2::{H2Connection, H2Connector};
use super::{
    HTTP_1_1, HTTP_2, HTTP_CONNECTING, HostSender, PoolKey, ProtocolVersionCell, default_port,
    retain_predicate, spawn_eviction_task,
};
use crate::metrics::ConnectionMetrics;

// ---- TLS connector ----------------------------------------------------------

/// Establishes a TCP/TLS connection and returns the raw IO stream.
///
/// ALPN is negotiated during the TLS handshake. The [`pool::negotiate`] inspector
/// reads the negotiated protocol and routes to the appropriate HTTP layer.
///
/// Plain HTTP connections always use HTTP/1.1. h2c (HTTP/2 cleartext) requires
/// either an HTTP Upgrade round trip or prior knowledge — neither fits a general-purpose
/// connector, so plain HTTP falls back to H1.
/// Use [`Protocol::Http2`](crate::Protocol::Http2) if h2c is required.
#[derive(Clone)]
struct TlsConnector {
    inner: HttpsConnector<HttpConnector>,
    metrics: ConnectionMetrics,
    connect_timeout: Duration,
}

impl TlsConnector {
    fn new(
        inner: HttpsConnector<HttpConnector>,
        metrics: ConnectionMetrics,
        connect_timeout: Duration,
    ) -> Self {
        Self {
            inner,
            metrics,
            connect_timeout,
        }
    }
}

impl Service<PoolKey> for TlsConnector {
    type Response = <HttpsConnector<HttpConnector> as Service<http::Uri>>::Response;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, (scheme, authority): PoolKey) -> Self::Future {
        let mut connector = self.inner.clone();
        let metrics = self.metrics.clone();
        let server_address = authority.host().to_owned();
        let server_port = default_port(&scheme, &authority);
        let url_scheme = scheme.as_str().to_owned();
        let connect_timeout = self.connect_timeout;

        Box::pin(async move {
            // The connector uses only scheme + authority to establish the TCP/TLS
            // connection; a path is required to build a syntactically valid URI.
            let uri = http::Uri::builder()
                .scheme(scheme)
                .authority(authority)
                .path_and_query("/")
                .build()
                .map_err(BoxError::from)?;

            // Track as connecting while TCP+TLS handshake runs.
            // Dropped when TLS completes and raw IO is returned to the caller.
            let attrs = metrics.connection_attrs(
                HTTP_CONNECTING,
                server_address,
                server_port,
                url_scheme,
                Some("connecting"),
            );
            let _connecting = metrics.counter().track(attrs);

            let io = tokio::time::timeout(connect_timeout, connector.ready().await?.call(uri))
                .await
                .map_err(|_| BoxError::from("connection timed out"))??;

            Ok(io)
        })
    }
}

// ---- H1 handshake -----------------------------------------------------------

/// Wraps a raw IO service and performs the HTTP/1.1 handshake, returning an
/// instrumented [`H1Connection`].
#[derive(Clone)]
struct Http1Handshake<S> {
    inner: S,
    metrics: ConnectionMetrics,
}

impl<S> Http1Handshake<S> {
    fn new(inner: S, metrics: ConnectionMetrics) -> Self {
        Self { inner, metrics }
    }
}

impl<S, IO> Service<PoolKey> for Http1Handshake<S>
where
    S: Service<PoolKey, Response = IO, Error = BoxError> + Clone + Send + 'static,
    S::Future: Send + 'static,
    IO: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    type Response = H1Connection;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, (scheme, authority): PoolKey) -> Self::Future {
        let io_fut = self.inner.call((scheme.clone(), authority.clone()));
        let metrics = self.metrics.clone();
        let server_address = authority.host().to_owned();
        let server_port = default_port(&scheme, &authority);
        let url_scheme = scheme.as_str().to_owned();

        Box::pin(async move {
            let io = io_fut.await?;
            let (sender, conn) = http1::handshake(io).await.map_err(BoxError::from)?;
            tokio::spawn(async move {
                let _ = conn.await;
            });
            Ok(H1Connection::new(
                sender,
                &metrics,
                server_address,
                server_port,
                url_scheme,
            ))
        })
    }
}

// ---- H2 handshake -----------------------------------------------------------

/// Wraps the slot-reader service from [`pool::negotiate`]'s upgrade path and
/// performs the HTTP/2 handshake, returning an instrumented [`H2Connection`].
#[derive(Clone)]
struct Http2Handshake<S> {
    inner: S,
    metrics: ConnectionMetrics,
    server_address: String,
    server_port: i64,
    url_scheme: String,
    keep_alive_interval: Duration,
    keep_alive_timeout: Duration,
    keep_alive_while_idle: bool,
}

impl<S, IO> Service<()> for Http2Handshake<S>
where
    S: Service<(), Response = IO, Error = BoxError> + Clone + Send + 'static,
    S::Future: Send + 'static,
    IO: hyper::rt::Read + hyper::rt::Write + Unpin + Send + 'static,
{
    type Response = H2Connection;
    type Error = BoxError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, (): ()) -> Self::Future {
        let io_fut = self.inner.call(());
        let metrics = self.metrics.clone();
        let server_address = self.server_address.clone();
        let server_port = self.server_port;
        let url_scheme = self.url_scheme.clone();
        let keep_alive_interval = self.keep_alive_interval;
        let keep_alive_timeout = self.keep_alive_timeout;
        let keep_alive_while_idle = self.keep_alive_while_idle;

        Box::pin(async move {
            let io = io_fut.await?;
            let (sender, conn) = http2::Builder::new(TokioExecutor::new())
                .timer(TokioTimer::new())
                .keep_alive_interval(keep_alive_interval)
                .keep_alive_timeout(keep_alive_timeout)
                .keep_alive_while_idle(keep_alive_while_idle)
                .handshake(io)
                .await
                .map_err(BoxError::from)?;
            tokio::spawn(async move {
                let _ = conn.await;
            });
            Ok(H2Connection::new(
                sender,
                &metrics,
                server_address,
                server_port,
                url_scheme,
            ))
        })
    }
}

// ---- Pool -------------------------------------------------------------------

/// Creates a [`HostSender`] that negotiates HTTP/1.1 or HTTP/2 via ALPN and routes
/// requests to the appropriate pool.
///
/// # Protocol detection
///
/// Uses [`pool::negotiate`] to route each connection: a [`pool::cache`] of
/// [`H1Connection`]s (fallback, HTTP/1.1) or a [`Singleton`] [`H2Connection`]
/// (upgrade, HTTP/2 multiplexed).
///
/// On the first request (or after reconnection), the TLS handshake completes and
/// the negotiate pool inspects the negotiated ALPN protocol. If H2 is detected,
/// the `Singleton` performs the H2 handshake, caches the connection, and returns
/// clones for all subsequent requests. If H1 is detected, the `Cache` performs the
/// H1 handshake and returns a pooled connection.
///
/// If the H2 connection dies (GOAWAY, TCP RST), [`Singleton`]'s internal
/// `poll_ready` error clears the singleton on the next request, which re-probes
/// ALPN transparently.
///
/// # Eviction
///
/// Two background tasks run independently:
/// - The H2 singleton is cleared when idle longer than `h2_idle_timeout`.
/// - The H1 cache evicts connections past `h1_idle_timeout` or `h1_max_idle`.
///
/// When the [`HostSender`] is dropped, both `DropGuard`s cancel the background
/// tasks promptly without waiting for the next interval.
pub(crate) fn new_sender(
    h1: H1Connector,
    h1_max_idle: usize,
    h1_idle_timeout: Duration,
    h2: H2Connector,
    h2_idle_timeout: Duration,
    key: PoolKey,
) -> HostSender {
    let (scheme, authority) = &key;
    let server_address = authority.host().to_owned();
    let server_port = default_port(scheme, authority);
    let url_scheme = scheme.as_str().to_owned();

    let (h1_inner, h1_metrics, h1_connect_timeout) = h1.into_parts();
    let mut negotiate = pool::negotiate::builder()
        .connect(TlsConnector::new(
            h1_inner,
            h1_metrics.clone(),
            h1_connect_timeout,
        ))
        .inspect(|io: &_| match io {
            // Inspect the ALPN protocol negotiated during the TLS handshake.
            // MaybeHttpsStream::Https wraps TokioIo<TlsStream<...>>, so we
            // call .inner() to get the TlsStream, then .get_ref() for the
            // rustls ClientConnection. Plain HTTP has no ALPN and falls back to H1.
            hyper_rustls::MaybeHttpsStream::Https(tls_io) => {
                let (_, rustls_conn) = tls_io.inner().get_ref();
                rustls_conn.alpn_protocol() == Some(b"h2")
            }
            hyper_rustls::MaybeHttpsStream::Http(_) => false,
        })
        .fallback(tower::layer::layer_fn({
            let metrics = h1_metrics.clone();
            move |inspector| {
                pool::cache::builder()
                    .executor(TokioExecutor::new())
                    .build(Http1Handshake::new(inspector, metrics.clone()))
            }
        }))
        .upgrade(tower::layer::layer_fn({
            let metrics = h1_metrics;
            let server_address = server_address.clone();
            let url_scheme = url_scheme.clone();
            move |inspected| {
                Singleton::new(Http2Handshake {
                    inner: inspected,
                    metrics: metrics.clone(),
                    server_address: server_address.clone(),
                    server_port,
                    url_scheme: url_scheme.clone(),
                    keep_alive_interval: h2.keep_alive_interval(),
                    keep_alive_timeout: h2.keep_alive_timeout(),
                    keep_alive_while_idle: h2.keep_alive_while_idle(),
                })
            }
        }))
        .build::<PoolKey>();

    // Clone pool services for eviction tasks. Clones share the same internal Arc
    // state as the services inside `negotiate`, so eviction affects the live pools.
    let h1_evict = Arc::new(Mutex::new(negotiate.fallback_mut().clone()));
    let h2_evict = Arc::new(Mutex::new(negotiate.upgrade_mut().clone()));

    let h1_guard = spawn_eviction_task(&h1_evict, h1_idle_timeout, move |cache, now| {
        let mut count = 0;
        cache.retain(|conn| {
            retain_predicate(
                conn.idle_since(),
                h1_idle_timeout,
                now,
                &mut count,
                h1_max_idle,
            )
        });
    });
    let h2_guard = spawn_eviction_task(&h2_evict, h2_idle_timeout, move |singleton, now| {
        singleton
            .retain(|conn| retain_predicate(conn.idle_since(), h2_idle_timeout, now, &mut 0, 1));
    });

    Arc::new(move |req, version: ProtocolVersionCell| {
        // Reference both guards so they are captured by this move closure and live
        // as long as the Arc. Without this, they would not be captured and would
        // fire cancel() immediately after new_sender returns.
        let _guards = (&h1_guard, &h2_guard);
        let mut pool = negotiate.clone();
        let k = key.clone();
        Box::pin(async move {
            pool.ready().await?;
            let mut svc = pool.call(k).await?;
            if svc.upgraded_ref().is_some() {
                version.set(HTTP_2);
            } else {
                version.set(HTTP_1_1);
            }
            svc.ready()
                .await
                .map_err(BoxError::from)?
                .call(req)
                .await
                .map_err(BoxError::from)
        })
    })
}
