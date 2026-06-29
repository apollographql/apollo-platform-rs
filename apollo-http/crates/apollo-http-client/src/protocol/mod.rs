use std::collections::BTreeSet;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::{CancellationToken, DropGuard};

use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use hyper::body::Incoming;
use tower::BoxError;

pub(crate) use apollo_http_shared::method::normalize_method;
pub(crate) use apollo_http_shared::protocol::{ProtocolVersionCell, version_str};

use crate::dns::DnsEviction;
use crate::error::HttpClientError;

pub(crate) mod alpn;
pub(crate) mod h1;
pub(crate) mod h2;
pub(crate) mod handshake;
#[cfg(unix)]
pub(crate) mod unix;

/// Identifies a connection pool by the destination it serves.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub(crate) struct Origin {
    pub(crate) scheme: http::uri::Scheme,
    pub(crate) authority: http::uri::Authority,
}

impl Origin {
    /// `server.address` for telemetry: the URI host for TCP connections, or the
    /// decoded socket path for `unix://`. Falls back to [`INVALID_SOCKET_PATH`]
    /// when the authority cannot be decoded or Unix sockets are not supported.
    pub(crate) fn address(&self) -> String {
        if self.scheme.as_str() == "unix" {
            #[cfg(unix)]
            return crate::protocol::unix::authority_to_str(&self.authority)
                .unwrap_or_else(|_| INVALID_SOCKET_PATH.to_owned());
            #[cfg(not(unix))]
            return INVALID_SOCKET_PATH.to_owned();
        }
        self.authority.host().to_owned()
    }

    /// `server.port` for telemetry: the URI port, defaulting to 443 for HTTPS
    /// and 80 for HTTP. Returns `None` for `unix://` connections.
    pub(crate) fn port(&self) -> Option<i64> {
        if self.scheme.as_str() == "unix" {
            return None;
        }
        let port = self.authority.port_u16().map(i64::from).unwrap_or_else(|| {
            if self.scheme == http::uri::Scheme::HTTPS {
                443
            } else {
                80
            }
        });
        Some(port)
    }
}

/// Placeholder recorded as `server.address` when a `unix://` socket path cannot
/// be decoded from the URI authority — either because the hex is malformed or
/// because the build has no Unix decoder compiled in.
pub(crate) const INVALID_SOCKET_PATH: &str = "<invalid socket path>";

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
pub(crate) type SendFuture = Pin<
    Box<dyn Future<Output = Result<http::Response<Incoming>, HttpClientError>> + Send + 'static>,
>;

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
/// Returns a guard that, when dropped, cancels the task promptly rather than waiting
/// for the next interval. The task also exits automatically when the pool is dropped.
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

// ---- TCP connect helper -----------------------------------------------------

/// Builds a synthetic URI from `key` and dispatches it through `connector`
/// under a connect timeout.
///
/// Maps timeouts to [`HttpClientError::ConnectionTimeout`] and any underlying
/// connector error to [`HttpClientError::Transport`]. The "/" path is required
/// to build a syntactically valid URI; the connector only uses scheme + authority.
pub(crate) async fn connect_with_timeout<S, IO>(
    mut connector: S,
    origin: Origin,
    timeout: std::time::Duration,
) -> Result<IO, HttpClientError>
where
    S: tower::Service<http::Uri, Response = IO>,
    S::Error: Into<BoxError>,
{
    let uri = http::Uri::builder()
        .scheme(origin.scheme)
        .authority(origin.authority)
        .path_and_query("/")
        .build()
        .map_err(|source| HttpClientError::InvalidUri { source })?;
    tokio::time::timeout(timeout, connector.call(uri))
        .await
        .map_err(|_| HttpClientError::ConnectionTimeout)?
        .map_err(|e| HttpClientError::Transport { source: e.into() })
}

// ---- Error helper -----------------------------------------------------------

/// Maps a [`BoxError`] emerging from a pool connector into [`HttpClientError`],
/// preserving any structured variant that was boxed into it (e.g.
/// [`HttpClientError::ProxyTunnel`], [`HttpClientError::ConnectionTimeout`]).
/// Errors that did not originate as an `HttpClientError` are wrapped as
/// [`HttpClientError::Transport`].
pub(crate) fn into_http_client_error(e: BoxError) -> HttpClientError {
    match e.downcast::<HttpClientError>() {
        Ok(http_err) => *http_err,
        Err(other) => HttpClientError::Transport { source: other },
    }
}

// ---- DNS eviction helper -----------------------------------------------------

/// Retry interval used when no TTL information is available (e.g. DNS was
/// unreachable at task startup). Long enough to avoid hammering a broken DNS
/// server; short enough to recover within a reasonable time once it comes back.
const DNS_RETRY_INTERVAL: Duration = Duration::from_secs(30);

/// Spawns a background task that re-resolves DNS after each TTL expiry and calls
/// `evict` when the resolved address set changes.
///
/// Returns a guard that cancels the task when dropped.
pub(super) fn spawn_dns_eviction_task(
    eviction: DnsEviction,
    evict: impl Fn() + Send + 'static,
) -> DropGuard {
    let cancel = CancellationToken::new();
    tokio::spawn({
        let cancel = cancel.clone();
        async move {
            tokio::select! {
                _ = cancel.cancelled() => {}
                _ = dns_eviction_loop(eviction, evict) => {}
            }
        }
    });
    cancel.drop_guard()
}

async fn dns_eviction_loop(eviction: DnsEviction, evict: impl Fn()) {
    let DnsEviction {
        resolver,
        ttl_override,
        hostname,
    } = eviction;
    // Clone for the expiry closure; the originals are moved into the lookup closure.
    let resolver_for_expiry = resolver.clone();
    let hostname_for_expiry = hostname.clone();
    run_dns_eviction_loop(
        ttl_override,
        move || resolver_for_expiry.cached_expiry(&hostname_for_expiry),
        move || {
            let r = resolver.clone();
            let h = hostname.clone();
            async move { r.lookup_addresses(&h).await }
        },
        evict,
    )
    .await
}

/// Core re-resolution loop, parameterised over the lookup and expiry functions
/// so the logic can be exercised in tests without a real DNS resolver.
async fn run_dns_eviction_loop<L, LF, E>(
    ttl_override: Option<Duration>,
    get_expiry: E,
    mut lookup: L,
    evict: impl Fn(),
) where
    L: FnMut() -> LF,
    LF: Future<Output = Result<BTreeSet<IpAddr>, BoxError>>,
    E: Fn() -> Option<std::time::Instant>,
{
    // Seed the baseline address set. By the time this task starts, the connection
    // is already established, so hickory's internal cache almost always has the
    // answer. If the lookup fails we start with no baseline — the first successful
    // re-resolution seeds it, and eviction only fires on confirmed changes after that.
    let mut prev_addrs = lookup().await.ok();

    loop {
        // Suspend until the TTL expires. `sleep_until` registers a wakeup with
        // Tokio's timer wheel — no thread is blocked and no CPU is consumed while
        // the task waits.
        let wake_at = match ttl_override {
            // Operator-supplied override: use a fixed interval from now.
            Some(d) => Instant::now() + d,
            // No override: use the TTL expiry recorded by the last resolution.
            None => match get_expiry() {
                Some(expiry) => Instant::from_std(expiry),
                // Expiry absent (e.g. DNS was unreachable at startup) — wait
                // before retrying rather than spinning.
                None => Instant::now() + DNS_RETRY_INTERVAL,
            },
        };
        sleep_until(wake_at).await;

        let new_addrs = match lookup().await {
            Ok(addrs) => addrs,
            // Re-resolution failed — keep the existing connection and retry next cycle.
            Err(_) => continue,
        };

        // Only evict when we have a confirmed baseline to compare against and the
        // full address set (A + AAAA) has changed. A change in any record triggers
        // recycling so the next request connects to the updated addresses.
        if prev_addrs.as_ref().is_some_and(|prev| *prev != new_addrs) {
            evict();
        }
        prev_addrs = Some(new_addrs);
    }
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
mod tests {
    use std::time::Duration;

    use super::{HttpClientError, into_http_client_error, retain_predicate};

    #[test]
    fn into_http_client_error_unwraps_boxed_proxy_tunnel() {
        let original = HttpClientError::ProxyTunnel {
            status: http::StatusCode::PROXY_AUTHENTICATION_REQUIRED,
        };
        let boxed: tower::BoxError = Box::new(original);

        let err = into_http_client_error(boxed);
        assert!(
            matches!(
                err,
                HttpClientError::ProxyTunnel {
                    status: http::StatusCode::PROXY_AUTHENTICATION_REQUIRED,
                }
            ),
            "expected ProxyTunnel, got {err}"
        );
    }

    #[test]
    fn into_http_client_error_unwraps_boxed_connection_timeout() {
        let boxed: tower::BoxError = Box::new(HttpClientError::ConnectionTimeout);

        let err = into_http_client_error(boxed);
        assert!(
            matches!(err, HttpClientError::ConnectionTimeout),
            "expected ConnectionTimeout, got {err}"
        );
    }

    #[test]
    fn into_http_client_error_wraps_unstructured_box_error_as_transport() {
        let boxed: tower::BoxError = "io error".into();

        let err = into_http_client_error(boxed);
        assert!(
            matches!(err, HttpClientError::Transport { .. }),
            "expected Transport, got {err}"
        );
    }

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

#[cfg(test)]
mod dns_eviction_tests {
    use std::collections::{BTreeSet, VecDeque};
    use std::future;
    use std::net::{IpAddr, Ipv4Addr};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use tower::BoxError;

    use crate::dns::HickoryResolver;
    use crate::dns::test_helpers::{empty_resolver, stub_resolver};

    use super::{DNS_RETRY_INTERVAL, run_dns_eviction_loop};

    /// Returns an eviction flag and the closure that sets it.
    fn eviction_flag() -> (Arc<AtomicBool>, impl Fn() + Send + 'static) {
        let flag = Arc::new(AtomicBool::new(false));
        let clone = flag.clone();
        (flag, move || clone.store(true, Ordering::SeqCst))
    }

    /// Returns a lookup closure backed by `resolver` that counts each call.
    fn make_stub_lookup(
        resolver: HickoryResolver,
        host: &'static str,
        call_count: Arc<AtomicU32>,
    ) -> impl FnMut() -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<BTreeSet<IpAddr>, BoxError>> + Send>,
    > {
        move || {
            call_count.fetch_add(1, Ordering::SeqCst);
            let r = resolver.clone();
            Box::pin(async move { r.lookup_addresses(host).await })
        }
    }

    /// When `ttl_override` is set, re-resolution fires after the override
    /// duration rather than the DNS TTL.
    #[tokio::test(start_paused = true)]
    async fn ttl_override_controls_wake_interval() {
        let override_dur = Duration::from_secs(10);
        let resolver =
            HickoryResolver::from_resolver(stub_resolver("myhost", Ipv4Addr::new(1, 2, 3, 4)));
        let call_count = Arc::new(AtomicU32::new(0));
        let (evicted, evict) = eviction_flag();

        let handle = tokio::spawn(run_dns_eviction_loop(
            Some(override_dur),
            || None,
            make_stub_lookup(resolver, "myhost", call_count.clone()),
            evict,
        ));

        // Let the task run its initial lookup so it registers sleep_until(T0 + override_dur)
        // before we advance the clock.
        tokio::task::yield_now().await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            1,
            "initial lookup should have fired"
        );

        // One ms short of the override — re-resolution not yet triggered.
        tokio::time::advance(override_dur - Duration::from_millis(1)).await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            1,
            "second lookup should not have fired"
        );

        // Advance past the override — re-resolution fires.
        tokio::time::advance(Duration::from_millis(2)).await;
        // Yield so the task can process the woken timer and run the second lookup.
        tokio::task::yield_now().await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            2,
            "second lookup should have fired"
        );
        assert!(!evicted.load(Ordering::SeqCst));

        handle.abort();
    }

    /// When no override is set and no cached expiry exists, re-resolution fires
    /// after `DNS_RETRY_INTERVAL`.
    #[tokio::test(start_paused = true)]
    async fn dns_retry_interval_used_when_no_expiry() {
        // `empty_resolver` fails all lookups. We pass `|| None` as the expiry
        // supplier so the loop uses DNS_RETRY_INTERVAL regardless of any cache state.
        let resolver = HickoryResolver::from_resolver(empty_resolver());
        let call_count = Arc::new(AtomicU32::new(0));
        let call_count_clone = call_count.clone();
        let (evicted, evict) = eviction_flag();

        let handle = tokio::spawn(run_dns_eviction_loop(
            None,
            || None, // no cached expiry → DNS_RETRY_INTERVAL
            move || {
                call_count_clone.fetch_add(1, Ordering::SeqCst);
                let r = resolver.clone();
                Box::pin(async move { r.lookup_addresses("unknown").await })
                    as std::pin::Pin<
                        Box<
                            dyn std::future::Future<Output = Result<BTreeSet<IpAddr>, BoxError>>
                                + Send,
                        >,
                    >
            },
            evict,
        ));

        // Let the task run its initial lookup (which fails) before advancing.
        tokio::task::yield_now().await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            1,
            "initial lookup should have fired"
        );

        tokio::time::advance(DNS_RETRY_INTERVAL - Duration::from_millis(1)).await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            1,
            "second lookup should not have fired"
        );

        tokio::time::advance(Duration::from_millis(2)).await;
        // Yield so the task can process the woken timer and run the second lookup.
        tokio::task::yield_now().await;
        assert_eq!(
            call_count.load(Ordering::SeqCst),
            2,
            "second lookup should have fired"
        );
        assert!(!evicted.load(Ordering::SeqCst));

        handle.abort();
    }

    /// When the address set is unchanged after re-resolution, the connection
    /// is not evicted.
    #[tokio::test(start_paused = true)]
    async fn unchanged_addresses_do_not_evict() {
        let resolver =
            HickoryResolver::from_resolver(stub_resolver("myhost", Ipv4Addr::new(1, 2, 3, 4)));
        let (evicted, evict) = eviction_flag();
        let override_dur = Duration::from_secs(1);

        let handle = tokio::spawn(run_dns_eviction_loop(
            Some(override_dur),
            || None,
            make_stub_lookup(resolver, "myhost", Arc::new(AtomicU32::new(0))),
            evict,
        ));

        // Let the task run its initial lookup so sleep_until is registered at T0.
        tokio::task::yield_now().await;

        tokio::time::advance(override_dur + Duration::from_millis(1)).await;
        // Yield so the loop processes the result before we check the flag.
        tokio::task::yield_now().await;
        assert!(!evicted.load(Ordering::SeqCst));

        handle.abort();
    }

    /// When the address set changes after re-resolution, the connection is evicted.
    ///
    /// Simulates an IP change by queuing two different results; there is no way to
    /// express a changing address set through a fixed stub resolver.
    #[tokio::test(start_paused = true)]
    async fn changed_addresses_trigger_eviction() {
        let queue: Arc<Mutex<VecDeque<Result<BTreeSet<IpAddr>, BoxError>>>> =
            Arc::new(Mutex::new(VecDeque::from([
                Ok(["1.2.3.4".parse().unwrap()].into()), // baseline
                Ok(["5.6.7.8".parse().unwrap()].into()), // changed — evict
            ])));
        let (evicted, evict) = eviction_flag();
        let override_dur = Duration::from_secs(1);

        let handle = tokio::spawn(run_dns_eviction_loop(
            Some(override_dur),
            || None,
            move || {
                future::ready(
                    queue
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| Ok(BTreeSet::new())),
                )
            },
            evict,
        ));

        // Let the task run its initial lookup so sleep_until is registered at T0.
        tokio::task::yield_now().await;

        tokio::time::advance(override_dur + Duration::from_millis(1)).await;
        // Yield so the task can process the woken timer and call evict().
        tokio::task::yield_now().await;
        assert!(evicted.load(Ordering::SeqCst));

        handle.abort();
    }

    /// When re-resolution fails, the connection is not evicted and the loop
    /// retries on the next cycle.
    ///
    /// Uses `empty_resolver` for the failure round and a queue to inject the
    /// subsequent recovery result.
    #[tokio::test(start_paused = true)]
    async fn failed_resolution_does_not_evict_and_retries() {
        // Queue: baseline, failure, recovery (same address).
        let queue: Arc<Mutex<VecDeque<Result<BTreeSet<IpAddr>, BoxError>>>> =
            Arc::new(Mutex::new(VecDeque::from([
                Ok(["1.2.3.4".parse().unwrap()].into()), // initial baseline
                Err("DNS failure".into()),               // re-resolution fails
                Ok(["1.2.3.4".parse().unwrap()].into()), // recovery — unchanged, no eviction
            ])));
        let (evicted, evict) = eviction_flag();
        let override_dur = Duration::from_secs(1);

        let handle = tokio::spawn(run_dns_eviction_loop(
            Some(override_dur),
            || None,
            move || {
                future::ready(
                    queue
                        .lock()
                        .unwrap()
                        .pop_front()
                        .unwrap_or_else(|| Ok(BTreeSet::new())),
                )
            },
            evict,
        ));

        // Let the task run its initial lookup so sleep_until is registered at T0.
        tokio::task::yield_now().await;

        // First re-resolution fails — no eviction.
        tokio::time::advance(override_dur + Duration::from_millis(1)).await;
        // Yield so the loop processes the failure and registers the next sleep_until.
        tokio::task::yield_now().await;
        assert!(!evicted.load(Ordering::SeqCst));

        // Second re-resolution succeeds with same addresses — still no eviction.
        tokio::time::advance(override_dur + Duration::from_millis(1)).await;
        // Yield so the loop processes the successful result.
        tokio::task::yield_now().await;
        assert!(!evicted.load(Ordering::SeqCst));

        handle.abort();
    }
}
