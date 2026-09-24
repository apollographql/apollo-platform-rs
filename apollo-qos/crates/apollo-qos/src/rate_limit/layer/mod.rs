//! A rate-limit layer that checks every local and global limit an application returns for a
//! request.
//!
//! See [`RateLimitLayer`].

use crate::rate_limit::Decision;
use crate::rate_limit::config::Mode;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::StoreError;
use crate::rate_limit::telemetry::recording::DecisionTelemetry;
use futures::future::BoxFuture;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use tower::BoxError;
use tower::Service;

pub(crate) mod classes;
pub(crate) mod error;
pub(crate) mod evaluate;
mod prepare;
mod resolved;
mod state;

pub use classes::AllowedClasses;
pub use classes::ClassesError;
pub use classes::MetricClasses;
pub use error::DecidedBy;
pub use error::PolicyError;
pub use error::RateLimitError;
pub use error::Rejection;
pub use error::RejectionKind;
pub use error::RejectionReason;
pub use error::RejectionSet;
pub use resolved::ResolvedLimit;
pub use state::ConfigurationLease;
pub use state::RateLimitState;
pub use state::Reservation;
pub use state::ReservationError;
pub use state::StateLimitsError;

/// The most limits one request may have, counting both modes.
pub const MAX_LIMITS: usize = 64;

/// A layer that admits a request only if every enforced limit that applies to it admits.
///
/// For each request the layer asks the application's `limits` callback which limits apply,
/// once with [`Mode::Enforce`] and then once with [`Mode::Observe`]. It checks every returned
/// limit before deciding: an admitting limit spends one unit of its budget even when another
/// limit rejects the request. Local limits are checked on this instance; all global limits of a
/// request go to the `store` in one call.
///
/// When any enforced limit rejects, the service returns a [`RateLimitError`] without calling the
/// inner service. Observed limits are checked and spend their own budgets, but never reject a
/// request or appear in the error.
///
/// # The limits callback
///
/// `limits` is called as `limits(&request, mode)` and returns a future resolving to the
/// [`ResolvedLimit`]s for that mode. Read what you need from the request before returning the
/// future; the future may then await an external policy lookup. Return an empty list when no
/// limits apply, and leave a limit out to exempt the request from it.
///
/// An error from the enforced call is returned from the service unchanged: nothing is checked
/// and the observed call is skipped. An error from the observed call drops the observed limits;
/// enforced limits are still checked.
///
/// # Errors
///
/// - The limits callback's error, for the enforced list.
/// - [`RateLimitError::InvalidPolicy`] when the enforced list is invalid: more than
///   [`MAX_LIMITS`] limits, a repeated name, or a rate, key prefix or `max_keys` outside its
///   bounds. An invalid observed list, or one that would exceed [`MAX_LIMITS`] or reuse an
///   enforced name, is dropped instead.
/// - [`RateLimitError::StateCapacityExceeded`] when the enforced list needs more local state
///   than the [`RateLimitState`] allows.
/// - [`RateLimitError::CallerAllowanceExceeded`], [`RateLimitError::ServiceCapacityExceeded`]
///   or [`RateLimitError::StoreUnavailable`] when an enforced limit rejects.
/// - The inner service's error.
///
/// Render these with [`apollo_errors::tower_http::ErrorLayer`], placed outside this layer.
///
/// # Store failures
///
/// When the store cannot answer a global limit, the limit's `on_unavailable` policy decides:
/// `allow` admits, `deny` rejects with [`RateLimitError::StoreUnavailable`], and `local` checks a
/// separate budget on this instance with the fallback's own rate. The store cannot answer when
/// its call fails, times out or returns a malformed reply, or when its circuit is open. Only the
/// checks it could not answer apply their policy; the others keep the store's decision. A quota
/// rejection from the store is never a failure. Use
/// [`NoStore`](crate::rate_limit::store::NoStore) when every limit is local.
///
/// A check the store could not answer may still have spent its global budget, so it is never
/// retried. Wrap the store in a
/// [`CircuitBreakerLayer`](crate::circuit_breaker::CircuitBreakerLayer) with
/// [`classifiers::any_store_error`](crate::circuit_breaker::classifiers::any_store_error) so that
/// an unavailable store is not called on every request while it is down.
///
/// An observed limit the store cannot answer never rejects, whatever its policy.
///
/// # Observability
///
/// Every check of an enforced limit increments the `apollo.qos.rate_limit.requests` counter
/// once, with these attributes:
///
/// | Attribute | Values |
/// | --- | --- |
/// | `apollo.qos.rate_limit.policy_class`, `apollo.qos.rate_limit.rate_class` | The limit's [`MetricClasses`], or `other` for a class not in the layer's [`AllowedClasses`] |
/// | `apollo.qos.rate_limit.scope` | `local` or `global` |
/// | `apollo.qos.rate_limit.decided_by` | `local`, `global`, or `fallback` when the store could not answer |
/// | `apollo.qos.rate_limit.status` | `accepted` or `rejected` |
/// | `apollo.qos.rate_limit.reason` | `admitted`, `quota_exhausted` or `store_unavailable` |
///
/// A rejection also carries `error.type` (`quota_exhausted`, `capacity_exhausted` or
/// `store_unavailable`) and `apollo.qos.rate_limit.error.code`, the diagnostic code of the
/// [`RateLimitError`] for that one limit. Limit names and keys are never attributes.
///
/// When the enforced list cannot be resolved or checked, the counter is incremented once for the
/// request, with status `rejected`, reason and `error.type` `callback_error`, and the error's
/// Apollo diagnostic code, or `_OTHER` for an error without one. Classes and scope are omitted,
/// since no limit was resolved. Don't count the returned error again.
///
/// Every check of an observed limit increments the `apollo.qos.rate_limit.observations` counter
/// once instead, with the same classes and scope and what it would have decided:
///
/// | `apollo.qos.rate_limit.observation.outcome` | `apollo.qos.rate_limit.reason` | When |
/// | --- | --- | --- |
/// | `would_allow` | `admitted` | The budget had allowance, and spent it |
/// | `would_reject` | `quota_exhausted` | The budget was exhausted |
/// | `cannot_evaluate` | `store_unavailable` | The store could not answer |
///
/// A check the store could not answer is never counted as `would_allow` or `would_reject`, even
/// when its unavailable policy admits: `apollo.qos.rate_limit.observation.fallback_outcome`
/// records what that policy would have decided, and `error.type` and
/// `apollo.qos.rate_limit.error.code` are `store_unavailable` and `rate_limit::unavailable`. An
/// observed list that cannot be resolved or checked increments the counter once with
/// `cannot_evaluate` and the `callback_error` attributes above.
///
/// Each count also has an `apollo.qos.rate_limit` span with the same attributes, plus
/// `apollo.qos.rate_limit.mode`. The span of a checked limit adds its
/// `apollo.qos.rate_limit.name` and `apollo.qos.rate_limit.rejection_kind`, and, when a budget
/// decided, that budget's `apollo.qos.rate_limit.limit`, `apollo.qos.rate_limit.period` and
/// `apollo.qos.rate_limit.reset_after` in seconds, and `apollo.qos.rate_limit.remaining`. The
/// spans of a request cover its whole evaluation, from before the callback to the last decision,
/// and end before the inner service is called. A span with an `error.type` has status Error.
/// Client keys are never recorded.
///
/// # Readiness
///
/// The service is ready when its inner service is ready. The store's readiness is awaited only
/// for requests with global limits.
///
/// # Example
///
/// ```rust
/// use apollo_errors::tower_http::ErrorLayer;
/// use apollo_qos::rate_limit::config::LimitConfig;
/// use apollo_qos::rate_limit::config::Mode;
/// use apollo_qos::rate_limit::config::StateLimits;
/// use apollo_qos::rate_limit::layer::AllowedClasses;
/// use apollo_qos::rate_limit::layer::MetricClasses;
/// use apollo_qos::rate_limit::layer::RateLimitLayer;
/// use apollo_qos::rate_limit::layer::RateLimitState;
/// use apollo_qos::rate_limit::layer::RejectionKind;
/// use apollo_qos::rate_limit::layer::ResolvedLimit;
/// use apollo_qos::rate_limit::store::ClientKey;
/// use apollo_qos::rate_limit::store::NoStore;
/// use apollo_qos::rate_limit::store::ScopedLimitName;
/// use http::Request;
/// use http::Response;
/// use tower::BoxError;
/// use tower::ServiceBuilder;
///
/// // Once at startup. Keep this state across configuration reloads.
/// let state = RateLimitState::new(StateLimits {
///     max_generations: 1024,
///     max_total_keys: 1_000_000,
/// })?;
///
/// let per_client: LimitConfig = apollo_configuration::parse_yaml(
///     "local: { max: 100, per: 1s, max_keys: 100000 }",
///     &Default::default(),
/// )?;
/// let name = ScopedLimitName::new("per_client")?;
///
/// let limits = move |request: &Request<()>, mode: Mode| {
///     let limits = if mode == Mode::Observe {
///         Ok(Vec::new())
///     } else {
///         client_key(request).map(|key| {
///             vec![ResolvedLimit::new(
///                 name.clone(),
///                 key,
///                 per_client.clone(),
///                 MetricClasses::new("client", "default"),
///                 RejectionKind::CallerAllowance,
///             )]
///         })
///     };
///     std::future::ready(limits)
/// };
///
/// fn client_key(request: &Request<()>) -> Result<ClientKey, BoxError> {
///     let client = request.headers().get("x-client-id").ok_or("missing client id")?;
///     Ok(ClientKey::new(bytes::Bytes::copy_from_slice(client.as_bytes()))?)
/// }
///
/// let classes = AllowedClasses::new(["client"], ["default"])?;
/// let service = ServiceBuilder::new()
///     .layer(ErrorLayer::new())
///     .layer(RateLimitLayer::new(state.clone(), NoStore, classes, limits))
///     .service(tower::service_fn(async |_request: Request<()>| {
///         Ok::<_, BoxError>(Response::new("ok".to_string()))
///     }));
/// # Ok::<(), BoxError>(())
/// ```
pub struct RateLimitLayer<S, L> {
    state: RateLimitState,
    store: S,
    classes: AllowedClasses,
    limits: Arc<L>,
    telemetry: DecisionTelemetry,
}

impl<S, L> RateLimitLayer<S, L> {
    /// Create a layer that checks the limits returned by `limits` against the budgets in
    /// `state`, sending global checks to `store`. Metrics carry only the `classes` allowed.
    ///
    /// `store` answers global checks, for example a
    /// [`RedisGlobalCheck`](crate::rate_limit::store::redis::RedisGlobalCheck), usually wrapped
    /// in a circuit breaker. Pass a clone of the same `state` to every layer that should share
    /// local budgets, including layers rebuilt after a configuration reload.
    pub fn new(state: RateLimitState, store: S, classes: AllowedClasses, limits: L) -> Self {
        Self {
            state,
            store,
            classes,
            limits: Arc::new(limits),
            telemetry: DecisionTelemetry::new(),
        }
    }
}

impl<S: Clone, L> Clone for RateLimitLayer<S, L> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            store: self.store.clone(),
            classes: self.classes.clone(),
            limits: self.limits.clone(),
            telemetry: self.telemetry.clone(),
        }
    }
}

impl<S: Clone, L, I> tower::Layer<I> for RateLimitLayer<S, L> {
    type Service = RateLimitService<S, L, I>;

    fn layer(&self, inner: I) -> Self::Service {
        RateLimitService {
            state: self.state.clone(),
            store: self.store.clone(),
            classes: self.classes.clone(),
            limits: self.limits.clone(),
            telemetry: self.telemetry.clone(),
            inner,
        }
    }
}

/// Service that calls its inner service only if every enforced limit admits. See
/// [`RateLimitLayer`].
pub struct RateLimitService<S, L, I> {
    state: RateLimitState,
    store: S,
    classes: AllowedClasses,
    limits: Arc<L>,
    telemetry: DecisionTelemetry,
    inner: I,
}

impl<S: Clone, L, I: Clone> Clone for RateLimitService<S, L, I> {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            store: self.store.clone(),
            classes: self.classes.clone(),
            limits: self.limits.clone(),
            telemetry: self.telemetry.clone(),
            inner: self.inner.clone(),
        }
    }
}

impl<Req, S, L, F, I> Service<Req> for RateLimitService<S, L, I>
where
    Req: Send + 'static,
    S: Service<Vec<LimitCheck>, Response = Vec<Result<Decision, StoreError>>, Error = BoxError>
        + Clone
        + Send
        + 'static,
    S::Future: Send,
    L: Fn(&Req, Mode) -> F + Send + Sync + 'static,
    F: Future<Output = Result<Vec<ResolvedLimit>, BoxError>> + Send + 'static,
    I: Service<Req> + Clone + Send + 'static,
    I::Error: Into<BoxError>,
    I::Future: Send,
{
    type Response = I::Response;
    type Error = BoxError;
    type Future = BoxFuture<'static, Result<I::Response, BoxError>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, request: Req) -> Self::Future {
        // Call the instance that was polled ready, leaving a fresh clone in its place.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let state = self.state.clone();
        let store = self.store.clone();
        let classes = self.classes.clone();
        let limits = self.limits.clone();
        let telemetry = self.telemetry.clone();

        Box::pin(async move {
            let mut recording = telemetry.start();
            let mut lists = Lists {
                state: &state,
                classes: &classes,
                names: HashSet::new(),
            };
            let enforced = limits(&request, Mode::Enforce);
            let mut entries = match lists.resolve(enforced, Mode::Enforce, MAX_LIMITS).await {
                Ok(entries) => entries,
                Err(error) => {
                    recording.failed(Mode::Enforce, error.as_ref());
                    recording.finish();
                    return Err(error);
                }
            };

            let room = MAX_LIMITS - entries.len();
            let observed = limits(&request, Mode::Observe);
            match lists.resolve(observed, Mode::Observe, room).await {
                Ok(observed) => entries.extend(observed),
                Err(error) => recording.failed(Mode::Observe, error.as_ref()),
            }

            let mut rejections = Vec::new();
            for outcome in evaluate::evaluate(entries, &state, store).await {
                recording.outcome(&outcome);
                if outcome.mode == Mode::Enforce {
                    rejections.extend(outcome.into_rejection());
                }
            }
            recording.finish();
            if let Some(error) = RateLimitError::rejected(rejections) {
                return Err(error.into());
            }

            inner.call(request).await.map_err(Into::into)
        })
    }
}

/// Prepares one request's lists of limits, one mode at a time.
struct Lists<'a> {
    state: &'a RateLimitState,
    classes: &'a AllowedClasses,
    /// The names the lists prepared so far use.
    names: HashSet<ScopedLimitName>,
}

impl Lists<'_> {
    /// Await the callback's `limits` in `mode` and prepare them for checking, with `room` for
    /// this many more limits.
    ///
    /// A failure is the callback's error, or the [`RateLimitError`] for a list that cannot be
    /// checked.
    async fn resolve(
        &mut self,
        limits: impl Future<Output = Result<Vec<ResolvedLimit>, BoxError>>,
        mode: Mode,
        room: usize,
    ) -> Result<Vec<prepare::Entry>, BoxError> {
        let limits = limits.await?;
        prepare::prepare(
            limits,
            mode,
            room,
            &mut self.names,
            self.state,
            self.classes,
        )
        .map_err(|refusal| RateLimitError::from(refusal).into())
    }
}
