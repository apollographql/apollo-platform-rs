use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use hyper::body::Incoming;
use tower::BoxError;

pub(crate) use apollo_http_shared::protocol::{HTTP_1_1, HTTP_2, ProtocolVersionCell};

/// Normalizes an HTTP method to one of the well-known values or `"_OTHER"`.
///
/// Per OTel semconv, `http.request.method` must be one of the enumerated standard methods
/// or `"_OTHER"` for non-standard ones.
pub(crate) fn normalize_method(method: &http::Method) -> &'static str {
    match method.as_str() {
        "GET" => "GET",
        "HEAD" => "HEAD",
        "POST" => "POST",
        "PUT" => "PUT",
        "DELETE" => "DELETE",
        "CONNECT" => "CONNECT",
        "OPTIONS" => "OPTIONS",
        "TRACE" => "TRACE",
        "PATCH" => "PATCH",
        _ => "_OTHER",
    }
}

pub(crate) mod alpn;
pub(crate) mod h1;
pub(crate) mod h2;

pub(crate) type PoolKey = (http::uri::Scheme, http::uri::Authority);

/// Protocol version reported while a TLS connection is being established, before
/// ALPN negotiation completes.
pub(crate) const HTTP_CONNECTING: &str = "unknown";

/// Returns the effective port for a connection, defaulting to 443 for HTTPS and 80 for HTTP.
///
/// Use this for metric attributes, where `server.port` is always required.
pub(crate) fn default_port(scheme: &http::uri::Scheme, authority: &http::uri::Authority) -> i64 {
    authority.port_u16().map(|p| p as i64).unwrap_or_else(|| {
        if *scheme == http::uri::Scheme::HTTPS {
            443
        } else {
            80
        }
    })
}

/// Returns the port for span attributes, or `None` if it is the default for the scheme.
///
/// Per OTel semconv, `server.port` on spans is conditionally required: only when not the
/// default port (443 for HTTPS, 80 for HTTP).
pub(crate) fn span_port(
    scheme: &http::uri::Scheme,
    authority: &http::uri::Authority,
) -> Option<i64> {
    let port = authority.port_u16()?;
    let default: u16 = if *scheme == http::uri::Scheme::HTTPS {
        443
    } else {
        80
    };
    (port != default).then_some(port as i64)
}

/// HTTP request body type for [`crate::HttpClient`].
///
/// Use `http_body_util` to construct bodies and call `.map_err(…).boxed()` to convert:
///
/// ```rust
/// use apollo_http_client::HttpBody;
/// use bytes::Bytes;
/// use http_body_util::{BodyExt, Empty, Full};
///
/// // Empty body (e.g. for GET requests)
/// let _: HttpBody = Empty::<Bytes>::new()
///     .map_err(|e: std::convert::Infallible| match e {})
///     .boxed();
///
/// // Fixed-size body (e.g. for POST)
/// let _: HttpBody = Full::new(Bytes::from_static(b"hello"))
///     .map_err(|e: std::convert::Infallible| match e {})
///     .boxed();
/// ```
pub type HttpBody = BoxBody<Bytes, BoxError>;

// ---- Host sender types ------------------------------------------------------

/// The future returned when a [`HostSender`] dispatches a request.
pub(crate) type SendFuture =
    Pin<Box<dyn Future<Output = Result<http::Response<Incoming>, BoxError>> + Send + 'static>>;

/// Sends HTTP requests to a specific host via its connection pool.
///
/// One `HostSender` exists per `(scheme, authority)` pair, created on first use and cached
/// for the lifetime of the client.
pub(crate) type HostSender =
    Arc<dyn Fn(http::Request<HttpBody>, ProtocolVersionCell) -> SendFuture + Send + Sync>;

// ---- Pool eviction helpers --------------------------------------------------

/// Spawns a background task that calls `evict` every `interval` to prune stale
/// connections from the pool.
///
/// The cache is accessed via a `Weak` reference so that dropping the [`HostSender`]
/// frees idle connections immediately without waiting for the task to wake. The
/// returned [`DropGuard`](tokio_util::sync::DropGuard) should be captured by the
/// [`HostSender`] closure: when the closure is dropped, the guard fires `cancel()`,
/// waking the task from its sleep so it exits promptly.
pub(super) fn spawn_eviction_task<C>(
    cache: &Arc<Mutex<C>>,
    interval: Duration,
    mut evict: impl FnMut(&mut C, Instant) + Send + 'static,
) -> tokio_util::sync::DropGuard
where
    C: Send + 'static,
{
    let cancel = CancellationToken::new();
    tokio::spawn({
        let weak = Arc::downgrade(cache);
        let cancel = cancel.clone();
        async move {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(interval) => {}
                }
                let Some(arc) = weak.upgrade() else { break };
                evict(&mut arc.lock().unwrap(), Instant::now());
            }
        }
    });
    cancel.drop_guard()
}

// ---- Pool retain helper -----------------------------------------------------

/// Returns whether a connection should be retained in the pool.
///
/// An idle connection is kept if its age is within `idle_timeout` and the running
/// `idle_count` is within `max_idle`. Active connections (no `idle_since`) are always kept.
pub(crate) fn retain_predicate(
    idle_since: Option<Instant>,
    idle_timeout: Duration,
    now: Instant,
    idle_count: &mut usize,
    max_idle: usize,
) -> bool {
    match idle_since {
        Some(t) => {
            if now.duration_since(t) >= idle_timeout {
                return false;
            }
            *idle_count += 1;
            *idle_count <= max_idle
        }
        None => true,
    }
}

#[cfg(test)]
mod retain_predicate_tests {
    use std::time::Duration;

    use super::retain_predicate;

    /// An active connection (idle_since = None) is always retained and does not
    /// count toward the idle limit.
    #[tokio::test(start_paused = true)]
    async fn active_connection_always_retained() {
        let now = tokio::time::Instant::now();
        let mut count = 0;
        assert!(retain_predicate(
            None,
            Duration::from_secs(1),
            now,
            &mut count,
            1
        ));
        assert_eq!(count, 0);
    }

    /// An idle connection younger than the timeout is retained.
    #[tokio::test(start_paused = true)]
    async fn idle_within_timeout_retained() {
        let idle_since = tokio::time::Instant::now();
        tokio::time::advance(Duration::from_secs(4)).await;
        let now = tokio::time::Instant::now();
        let mut count = 0;
        assert!(retain_predicate(
            Some(idle_since),
            Duration::from_secs(5),
            now,
            &mut count,
            1
        ));
        assert_eq!(count, 1);
    }

    /// An idle connection that has exceeded the timeout is evicted.
    #[tokio::test(start_paused = true)]
    async fn idle_past_timeout_evicted() {
        let idle_since = tokio::time::Instant::now();
        tokio::time::advance(Duration::from_secs(6)).await;
        let now = tokio::time::Instant::now();
        let mut count = 0;
        assert!(!retain_predicate(
            Some(idle_since),
            Duration::from_secs(5),
            now,
            &mut count,
            1
        ));
    }

    /// The idle count limit evicts connections beyond max_idle, even if they are
    /// within the timeout.
    #[tokio::test(start_paused = true)]
    async fn idle_count_limit_evicts_excess() {
        let idle_since = tokio::time::Instant::now();
        let now = tokio::time::Instant::now();
        let mut count = 0;
        assert!(retain_predicate(
            Some(idle_since),
            Duration::from_secs(60),
            now,
            &mut count,
            2
        ));
        assert!(retain_predicate(
            Some(idle_since),
            Duration::from_secs(60),
            now,
            &mut count,
            2
        ));
        assert!(!retain_predicate(
            Some(idle_since),
            Duration::from_secs(60),
            now,
            &mut count,
            2
        ));
    }
}
