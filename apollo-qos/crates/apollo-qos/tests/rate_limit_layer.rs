//! The multi-limit rate-limit layer, through its public API.

use apollo_errors::tower_http::ErrorLayer;
use apollo_opentelemetry_test::TelemetryContext;
use apollo_opentelemetry_test::assert_metric;
use apollo_opentelemetry_test::assert_metrics_snapshot;
use apollo_opentelemetry_test::assert_span;
use apollo_opentelemetry_test::assert_spans_snapshot;
use apollo_qos::circuit_breaker::CircuitBreakerConfig;
use apollo_qos::circuit_breaker::CircuitBreakerLayer;
use apollo_qos::circuit_breaker::CircuitBreakerService;
use apollo_qos::circuit_breaker::classifiers;
use apollo_qos::circuit_breaker::classifiers::AnyStoreError;
use apollo_qos::circuit_breaker::is_circuit_open;
use apollo_qos::rate_limit::Decision;
use apollo_qos::rate_limit::QuotaSnapshot;
use apollo_qos::rate_limit::config::LimitConfig;
use apollo_qos::rate_limit::config::LimitEntryConfig;
use apollo_qos::rate_limit::config::LocalLimitConfig;
use apollo_qos::rate_limit::config::Mode;
use apollo_qos::rate_limit::config::RateConfig;
use apollo_qos::rate_limit::config::StateLimits;
use apollo_qos::rate_limit::layer::AllowedClasses;
use apollo_qos::rate_limit::layer::DecidedBy;
use apollo_qos::rate_limit::layer::MetricClasses;
use apollo_qos::rate_limit::layer::PolicyError;
use apollo_qos::rate_limit::layer::RateLimitError;
use apollo_qos::rate_limit::layer::RateLimitLayer;
use apollo_qos::rate_limit::layer::RateLimitState;
use apollo_qos::rate_limit::layer::RejectionKind;
use apollo_qos::rate_limit::layer::RejectionReason;
use apollo_qos::rate_limit::layer::Reservation;
use apollo_qos::rate_limit::layer::ReservationError;
use apollo_qos::rate_limit::layer::ResolvedLimit;
use apollo_qos::rate_limit::store::ClientKey;
use apollo_qos::rate_limit::store::LimitCheck;
use apollo_qos::rate_limit::store::Namespace;
use apollo_qos::rate_limit::store::NoStore;
use apollo_qos::rate_limit::store::ProtocolError;
use apollo_qos::rate_limit::store::ScopedLimitName;
use apollo_qos::rate_limit::store::StoreError;
use apollo_qos::rate_limit::store::redis::RedisGlobalCheck;
use apollo_qos::rate_limit::store::redis::RedisScriptRunner;
use apollo_qos::rate_limit::store::redis::ScriptReply;
use http::Request;
use http::Response;
use http::StatusCode;
use indoc::indoc;
use std::collections::HashMap;
use std::error::Error as _;
use std::future::Future;
use std::future::Ready;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;
use tower::BoxError;
use tower::Layer as _;
use tower::Service;
use tower::ServiceExt as _;
use tower::timeout::error::Elapsed;
use tower::util::BoxCloneService;

mod common;
use common::parse_config_with_vars;

const CLIENT_HEADER: &str = "x-client-id";

/// One limit a [`Policy`] applies to every request, counted against the request's client unless
/// it has a fixed key.
#[derive(Clone)]
struct Limit {
    name: &'static str,
    policy_class: &'static str,
    config: LimitConfig,
    kind: RejectionKind,
    key: Option<&'static str>,
}

impl Limit {
    fn classes(&self) -> MetricClasses {
        MetricClasses::new(self.policy_class, "default")
    }

    /// Count every request against the one budget of `key`, such as a downstream service's name.
    fn keyed(mut self, key: &'static str) -> Self {
        self.key = Some(key);
        self
    }
}

/// A limit named `name`, parsed from its YAML configuration with `${env.NAME}` variables.
fn limit_with(name: &'static str, yaml: &str, vars: &[(&str, &str)]) -> Limit {
    Limit {
        name,
        policy_class: "edge",
        config: parse_config_with_vars(yaml, vars).expect("valid limit configuration"),
        kind: RejectionKind::CallerAllowance,
        key: None,
    }
}

/// A limit named `name`, parsed from its YAML configuration.
fn limit(name: &'static str, yaml: &str) -> Limit {
    limit_with(name, yaml, &[])
}

/// A local limit of `max` requests per minute.
fn local(name: &'static str, max: &str) -> Limit {
    local_with_keys(name, max, "100")
}

/// A local limit of `max` requests per minute that retains at most `max_keys` clients.
fn local_with_keys(name: &'static str, max: &str, max_keys: &str) -> Limit {
    let yaml = indoc! {"
        local:
          max: ${env.MAX}
          per: 60s
          max_keys: ${env.MAX_KEYS}
    "};
    limit_with(name, yaml, &[("MAX", max), ("MAX_KEYS", max_keys)])
}

/// A global limit that admits unless the store says otherwise, and admits when the store cannot
/// answer.
fn global(name: &'static str) -> Limit {
    limit(name, "global: { max: 10, per: 60s, on_unavailable: allow }")
}

/// A limits callback that returns the same lists for every request and records each call.
#[derive(Clone, Default)]
struct Policy {
    enforce: Vec<Limit>,
    observe: Vec<Limit>,
    /// The mode whose lookup fails with [`LookupError`], if any.
    failing: Option<Mode>,
    calls: Arc<Mutex<Vec<Mode>>>,
}

/// The error of a policy lookup that failed.
#[derive(Debug, apollo_errors::Error, miette::Diagnostic)]
enum LookupError {
    #[error("the policy service is unavailable")]
    #[diagnostic(code(policy::unavailable))]
    Unavailable,
}

impl Policy {
    fn new(enforce: Vec<Limit>, observe: Vec<Limit>) -> Self {
        Self {
            enforce,
            observe,
            failing: None,
            calls: Arc::default(),
        }
    }

    /// Fail every lookup of `mode`'s limits with [`LookupError`].
    fn failing(mut self, mode: Mode) -> Self {
        self.failing = Some(mode);
        self
    }

    /// The mode of every call so far, in order.
    fn calls(&self) -> Vec<Mode> {
        self.calls.lock().unwrap().clone()
    }

    /// Resolve this policy's limits for the request's client. A request without a client fails.
    fn resolve(
        &self,
        request: &Request<()>,
        mode: Mode,
    ) -> Ready<Result<Vec<ResolvedLimit>, BoxError>> {
        self.calls.lock().unwrap().push(mode);
        if self.failing == Some(mode) {
            return std::future::ready(Err(LookupError::Unavailable.into()));
        }
        let limits = match mode {
            Mode::Enforce => &self.enforce,
            Mode::Observe => &self.observe,
        };
        let resolved = client_key(request).map(|key| {
            limits
                .iter()
                .map(|limit| {
                    ResolvedLimit::new(
                        ScopedLimitName::new(limit.name).unwrap(),
                        limit
                            .key
                            .map_or_else(|| key.clone(), |key| ClientKey::new(key).unwrap()),
                        limit.config.clone(),
                        limit.classes(),
                        limit.kind,
                    )
                })
                .collect()
        });
        std::future::ready(resolved)
    }
}

fn client_key(request: &Request<()>) -> Result<ClientKey, BoxError> {
    let client = request
        .headers()
        .get(CLIENT_HEADER)
        .ok_or("missing client id")?;
    Ok(ClientKey::new(bytes::Bytes::copy_from_slice(
        client.as_bytes(),
    ))?)
}

/// How the [`FakeStore`] answers a limit's checks.
#[derive(Clone, Copy)]
enum Answer {
    Reject,
    Fail,
}

/// An in-process check service that answers each global check as scripted for its limit,
/// admitting by default, and records every batch it receives.
#[derive(Clone, Default)]
struct FakeStore {
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    batches: Arc<Mutex<Vec<Vec<String>>>>,
}

impl FakeStore {
    fn answer(self, name: &str, answer: Answer) -> Self {
        self.answers
            .lock()
            .unwrap()
            .insert(name.to_string(), answer);
        self
    }

    /// Every batch received so far, each check written as `mode:name`.
    fn batches(&self) -> Vec<Vec<String>> {
        self.batches.lock().unwrap().clone()
    }
}

impl Service<Vec<LimitCheck>> for FakeStore {
    type Response = Vec<Result<Decision, StoreError>>;
    type Error = BoxError;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, checks: Vec<LimitCheck>) -> Self::Future {
        let namespace = Namespace::new("test").unwrap();
        let answers = self.answers.lock().unwrap();
        let quota = QuotaSnapshot {
            remaining: 0,
            reset_after: Duration::from_secs(60),
        };
        let mut batch = Vec::new();
        let results = checks
            .iter()
            .map(|check| {
                // Stored keys start with `rl1:e:` for enforced budgets and `rl1:o:` for observed.
                let mode = if check.key().to_redis_key(&namespace).starts_with("rl1:o:") {
                    "observe"
                } else {
                    "enforce"
                };
                batch.push(format!("{mode}:{}", check.name().as_str()));
                match answers.get(check.name().as_str()).copied() {
                    None => Ok(Decision::Admitted { quota }),
                    Some(Answer::Reject) => Ok(Decision::Rejected {
                        quota,
                        retry_after: Duration::from_secs(6),
                    }),
                    Some(Answer::Fail) => Err(ProtocolError::ReplyShape.into()),
                }
            })
            .collect();
        self.batches.lock().unwrap().push(batch);
        std::future::ready(Ok(results))
    }
}

/// A rate-limit layer over an inner service that counts the requests reaching it.
struct Harness {
    service: BoxCloneService<Request<()>, Response<String>, BoxError>,
    inner_calls: Arc<AtomicUsize>,
}

impl Harness {
    fn new<S>(state: &RateLimitState, store: S, policy: &Policy) -> Self
    where
        S: Service<Vec<LimitCheck>, Response = Vec<Result<Decision, StoreError>>, Error = BoxError>
            + Clone
            + Send
            + 'static,
        S::Future: Send,
    {
        let inner_calls = Arc::new(AtomicUsize::new(0));
        let counter = inner_calls.clone();
        let inner = tower::service_fn(move |_request: Request<()>| {
            counter.fetch_add(1, Ordering::SeqCst);
            std::future::ready(Ok::<_, BoxError>(Response::new("ok".to_string())))
        });
        let policy = policy.clone();
        let layer = RateLimitLayer::new(
            state.clone(),
            store,
            classes(),
            move |request: &Request<()>, mode| policy.resolve(request, mode),
        );
        Self {
            service: BoxCloneService::new(layer.layer(inner)),
            inner_calls,
        }
    }

    /// Send a request from `client`.
    async fn send(&mut self, client: &str) -> Result<Response<String>, BoxError> {
        let request = Request::builder()
            .header(CLIENT_HEADER, client)
            .body(())
            .unwrap();
        self.service.ready().await?.call(request).await
    }

    /// Send a request from `client` that must fail, returning the error.
    async fn rejected_error(&mut self, client: &str) -> BoxError {
        self.send(client)
            .await
            .expect_err("request should be refused")
    }

    /// Send a request from `client` that must be rate-limited, returning the error.
    async fn rejected(&mut self, client: &str) -> RateLimitError {
        let error = self
            .send(client)
            .await
            .expect_err("request should be refused");
        *error
            .downcast::<RateLimitError>()
            .expect("a rate-limit error")
    }

    fn inner_calls(&self) -> usize {
        self.inner_calls.load(Ordering::SeqCst)
    }
}

fn state() -> RateLimitState {
    RateLimitState::new(StateLimits {
        max_generations: 16,
        max_total_keys: 10_000,
    })
    .unwrap()
}

fn limits(max_generations: u32, max_total_keys: u32) -> StateLimits {
    StateLimits {
        max_generations,
        max_total_keys,
    }
}

/// Reserve the state for a configuration with `limits` whose limits are those of `policy`.
fn reserve(
    state: &RateLimitState,
    limits: StateLimits,
    policy: &Policy,
) -> Result<Reservation, ReservationError> {
    let configured: Vec<_> = [
        (Mode::Enforce, &policy.enforce),
        (Mode::Observe, &policy.observe),
    ]
    .into_iter()
    .flat_map(|(mode, limits)| {
        limits.iter().map(move |limit| {
            let entry = LimitEntryConfig {
                mode,
                limit: limit.config.clone(),
            };
            let name = ScopedLimitName::new(limit.name).unwrap();
            (name, entry, limit.classes())
        })
    })
    .collect();
    let configured = configured
        .iter()
        .map(|(name, entry, classes)| (name, entry, classes));
    state.reserve(limits, &classes(), configured)
}

/// The classes every test layer allows.
fn classes() -> AllowedClasses {
    AllowedClasses::new(["edge", "account"], ["default"]).unwrap()
}

/// The names of the limits that rejected, in the order the limits were returned.
fn rejected_names(error: &RateLimitError) -> Vec<&str> {
    error
        .rejections()
        .expect("budgets were checked")
        .iter()
        .map(|rejection| rejection.name().as_str())
        .collect()
}

#[tokio::test(start_paused = true)]
async fn each_request_resolves_its_enforced_then_its_observed_limits_once() {
    let policy = Policy::new(vec![local("enforced", "10")], vec![local("observed", "10")]);
    let mut harness = Harness::new(&state(), NoStore, &policy);

    harness.send("a").await.unwrap();
    harness.send("a").await.unwrap();

    use Mode::*;
    assert_eq!(policy.calls(), [Enforce, Observe, Enforce, Observe]);
    assert_eq!(harness.inner_calls(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_callback_error_fails_the_request_before_observing_or_checking() {
    let store = FakeStore::default();
    let policy = Policy::new(vec![global("shared")], vec![global("observed")]);
    let mut harness = Harness::new(&state(), store.clone(), &policy);

    let request = Request::builder().body(()).unwrap();
    let error = harness.service.ready().await.unwrap().call(request).await;

    assert_eq!(error.unwrap_err().to_string(), "missing client id");
    assert_eq!(policy.calls(), [Mode::Enforce]);
    assert!(store.batches().is_empty());
    assert_eq!(harness.inner_calls(), 0);
}

#[tokio::test(start_paused = true)]
async fn each_failed_enforced_list_is_counted_once_with_its_diagnostic_code() {
    let ctx = TelemetryContext::new();
    let limit = || local("limit", "1");

    // A callback error with an Apollo diagnostic code, and one without.
    let failing = Policy::new(vec![limit()], vec![limit()]).failing(Mode::Enforce);
    Harness::new(&state(), NoStore, &failing)
        .rejected_error("a")
        .await;
    let mut harness = Harness::new(&state(), NoStore, &Policy::new(vec![limit()], Vec::new()));
    let request = Request::builder().body(()).unwrap();
    harness
        .service
        .ready()
        .await
        .unwrap()
        .call(request)
        .await
        .unwrap_err();

    // A list that is invalid, and one that needs more state than the bounds allow.
    let duplicated = Policy::new(vec![limit(), limit()], Vec::new());
    Harness::new(&state(), NoStore, &duplicated)
        .rejected("a")
        .await;
    let small = RateLimitState::new(limits(1, 100)).unwrap();
    let two = Policy::new(vec![limit(), local("other", "1")], Vec::new());
    Harness::new(&small, NoStore, &two).rejected("a").await;

    assert_metrics_snapshot!(ctx, @r#"
    - name: apollo.qos.rate_limit.requests
      description: Number of enforced rate-limit checks and failures to resolve enforced limits
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.error.code: _OTHER
              apollo.qos.rate_limit.reason: callback_error
              apollo.qos.rate_limit.status: rejected
              error.type: callback_error
            value: 1
          - attributes:
              apollo.qos.rate_limit.error.code: "policy::unavailable"
              apollo.qos.rate_limit.reason: callback_error
              apollo.qos.rate_limit.status: rejected
              error.type: callback_error
            value: 1
          - attributes:
              apollo.qos.rate_limit.error.code: "rate_limit::invalid_policy"
              apollo.qos.rate_limit.reason: callback_error
              apollo.qos.rate_limit.status: rejected
              error.type: callback_error
            value: 1
          - attributes:
              apollo.qos.rate_limit.error.code: "rate_limit::state_capacity_exceeded"
              apollo.qos.rate_limit.reason: callback_error
              apollo.qos.rate_limit.status: rejected
              error.type: callback_error
            value: 1
        is_monotonic: true
        temporality: Cumulative
    "#);
}

#[tokio::test(start_paused = true)]
async fn an_invalid_enforced_list_is_refused_before_any_budget_is_checked() {
    let state = state();
    let store = FakeStore::default();
    let duplicated = Policy::new(
        vec![local("single", "1"), global("shared"), local("single", "1")],
        vec![local("observed", "1")],
    );
    let mut harness = Harness::new(&state, store.clone(), &duplicated);

    let error = harness.rejected("a").await;

    assert!(matches!(
        error,
        RateLimitError::InvalidPolicy {
            cause: PolicyError::DuplicateName
        }
    ));
    assert_eq!(duplicated.calls(), [Mode::Enforce]);
    assert!(store.batches().is_empty());
    assert_eq!(harness.inner_calls(), 0);

    // The refused request spent nothing: the one-request budget still admits.
    let valid = Policy::new(vec![local("single", "1")], Vec::new());
    let mut harness = Harness::new(&state, store, &valid);
    harness.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn every_limit_is_checked_after_one_rejects_and_admitting_limits_spend() {
    let store = FakeStore::default();
    let policy = Policy::new(
        vec![
            local("exhausted", "1"),
            local("spare", "2"),
            global("shared"),
        ],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), store.clone(), &policy);
    harness.send("a").await.unwrap();

    // `exhausted` rejects; `spare` still admits and spends its last unit, and `shared` is
    // still checked in the store.
    let error = harness.rejected("a").await;
    assert_eq!(rejected_names(&error), ["exhausted"]);
    assert_eq!(store.batches().len(), 2);

    let error = harness.rejected("a").await;
    assert_eq!(rejected_names(&error), ["exhausted", "spare"]);
    assert_eq!(harness.inner_calls(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_rejection_spends_nothing() {
    let policy = Policy::new(
        vec![limit(
            "per_second",
            "local: { max: 1, per: 1s, max_keys: 100 }",
        )],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), NoStore, &policy);
    harness.send("a").await.unwrap();
    harness.rejected("a").await;
    harness.rejected("a").await;

    // Had the rejections spent, the budget would still be exhausted a second later.
    tokio::time::advance(Duration::from_secs(1)).await;
    harness.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn observed_limits_never_reject() {
    let store = FakeStore::default().answer("observed_shared", Answer::Reject);
    let policy = Policy::new(
        Vec::new(),
        vec![local("observed", "1"), global("observed_shared")],
    );
    let mut harness = Harness::new(&state(), store.clone(), &policy);

    for _ in 0..3 {
        harness.send("a").await.unwrap();
    }

    assert_eq!(harness.inner_calls(), 3);
    assert_eq!(store.batches(), vec![vec!["observe:observed_shared"]; 3]);
}

#[tokio::test(start_paused = true)]
async fn a_mixed_list_checks_both_modes_together_and_rejects_only_on_enforced_limits() {
    let store = FakeStore::default().answer("observed_shared", Answer::Reject);
    let policy = Policy::new(
        vec![local("caller", "1"), global("shared")],
        vec![local("observed", "1"), global("observed_shared")],
    );
    let mut harness = Harness::new(&state(), store.clone(), &policy);

    // Admitted although both observed limits would reject from the second request on.
    harness.send("a").await.unwrap();
    let error = harness.rejected("a").await;

    assert_eq!(rejected_names(&error), ["caller"]);
    assert_eq!(
        store.batches(),
        vec![vec!["enforce:shared", "observe:observed_shared"]; 2]
    );
    assert_eq!(harness.inner_calls(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_invalid_observed_list_is_dropped_and_enforced_limits_still_apply() {
    let store = FakeStore::default();
    // The observed list reuses an enforced name, so none of it is checked.
    let policy = Policy::new(
        vec![local("single", "1")],
        vec![global("observed_shared"), local("single", "1")],
    );
    let mut harness = Harness::new(&state(), store.clone(), &policy);

    harness.send("a").await.unwrap();
    let error = harness.rejected("a").await;

    assert_eq!(rejected_names(&error), ["single"]);
    assert!(store.batches().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_local_budget_keeps_the_max_keys_it_was_created_with() {
    // Room for two reserved keys in total.
    let state = RateLimitState::new(StateLimits {
        max_generations: 16,
        max_total_keys: 2,
    })
    .unwrap();
    let small = Policy::new(vec![local_with_keys("single", "1", "1")], Vec::new());
    Harness::new(&state, NoStore, &small)
        .send("a")
        .await
        .unwrap();

    // A layer rebuilt with a larger `max_keys` continues the same budget: the client's spend is
    // kept, and the larger bound is not reserved, which would exceed the state's two keys.
    let larger = Policy::new(vec![local_with_keys("single", "1", "100")], Vec::new());
    let error = Harness::new(&state, NoStore, &larger).rejected("a").await;
    assert!(matches!(
        error,
        RateLimitError::CallerAllowanceExceeded { .. }
    ));

    // The original one-key reservation still leaves room for one more.
    let other = Policy::new(vec![local_with_keys("other", "1", "1")], Vec::new());
    Harness::new(&state, NoStore, &other)
        .send("a")
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn layers_sharing_a_state_share_local_budgets_by_name_and_rate() {
    let state = state();
    let policy = Policy::new(vec![local("single", "1")], Vec::new());
    Harness::new(&state, NoStore, &policy)
        .send("a")
        .await
        .unwrap();

    // A layer rebuilt with the same state and limit continues the same budget, per client.
    let mut rebuilt = Harness::new(&state, NoStore, &policy);
    rebuilt.rejected("a").await;
    rebuilt.send("b").await.unwrap();

    // A changed rate, or a separate state, starts a fresh budget.
    let changed = Policy::new(vec![local("single", "2")], Vec::new());
    Harness::new(&state, NoStore, &changed)
        .send("a")
        .await
        .unwrap();
    Harness::new(&self::state(), NoStore, &policy)
        .send("a")
        .await
        .unwrap();

    // The shared budget refills with time.
    tokio::time::advance(Duration::from_secs(60)).await;
    rebuilt.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_request_needing_more_local_state_than_allowed_is_refused() {
    let state = RateLimitState::new(StateLimits {
        max_generations: 1,
        max_total_keys: 10_000,
    })
    .unwrap();
    let two_maps = Policy::new(vec![local("first", "1"), local("second", "1")], Vec::new());
    let mut harness = Harness::new(&state, NoStore, &two_maps);

    let error = harness.rejected("a").await;

    assert!(matches!(error, RateLimitError::StateCapacityExceeded));
    assert_eq!(harness.inner_calls(), 0);

    // Nothing was reserved, so a request needing one map still fits.
    let one_map = Policy::new(vec![local("second", "1")], Vec::new());
    Harness::new(&state, NoStore, &one_map)
        .send("a")
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_limit_that_stops_being_used_frees_its_state_once_its_spend_refills() {
    let state = RateLimitState::new(StateLimits {
        max_generations: 1,
        max_total_keys: 10_000,
    })
    .unwrap();
    let old = Policy::new(vec![global("old")], Vec::new());
    Harness::new(&state, FakeStore::default(), &old)
        .send("a")
        .await
        .unwrap();

    // The old limit may still have live spend in the store, so its generation is kept.
    let new = Policy::new(vec![global("new")], Vec::new());
    let mut harness = Harness::new(&state, FakeStore::default(), &new);
    let error = harness.rejected("a").await;
    assert!(matches!(error, RateLimitError::StateCapacityExceeded));

    // A minute after its last check everything it spent has refilled, and the new limit fits.
    tokio::time::advance(Duration::from_secs(60)).await;
    harness.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_unchanged_reload_continues_local_and_fallback_budgets_across_old_and_new_layers() {
    let state = state();
    let bounds = limits(16, 10_000);
    let policy = Policy::new(
        vec![
            local("local", "10"),
            limit(
                "shared",
                indoc! {"
                    global:
                      max: 100
                      per: 60s
                      on_unavailable:
                        local: { max: 10, per: 60s, max_keys: 100 }
                "},
            ),
        ],
        Vec::new(),
    );
    let old_lease = reserve(&state, bounds, &policy).unwrap().activate();
    let mut old = Harness::new(&state, NoStore, &policy);
    for _ in 0..8 {
        old.send("a").await.unwrap();
    }

    // The reloaded configuration activates while the old layer still serves requests.
    let new_lease = reserve(&state, bounds, &policy).unwrap().activate();
    let mut new = Harness::new(&state, NoStore, &policy);
    new.send("a").await.unwrap();
    old.send("a").await.unwrap();
    drop(old_lease);

    // Together the two layers had a single burst of 10 for both the local limit and the
    // fallback that answered for the unavailable store.
    let error = new.rejected("a").await;
    assert_eq!(rejected_names(&error), ["local", "shared"]);
    old.rejected("a").await;
    drop(new_lease);
}

#[tokio::test(start_paused = true)]
async fn a_configuration_that_does_not_fit_is_refused_and_the_active_one_keeps_serving() {
    let state = RateLimitState::new(limits(2, 100)).unwrap();
    let active = Policy::new(vec![local_with_keys("active", "1", "60")], Vec::new());
    let _lease = reserve(&state, limits(2, 100), &active).unwrap().activate();

    let too_many_keys = Policy::new(vec![local_with_keys("large", "1", "41")], Vec::new());
    assert!(matches!(
        reserve(&state, limits(2, 100), &too_many_keys).err(),
        Some(ReservationError::StateCapacityExceeded {
            mode: Mode::Enforce
        })
    ));
    // Built without validation, as an application's own configuration types might.
    let invalid = Policy::new(
        vec![Limit {
            name: "invalid",
            policy_class: "edge",
            config: LimitConfig::Local(LocalLimitConfig {
                rate: RateConfig::new(1, Duration::from_secs(1)).unwrap(),
                max_keys: 0,
            }),
            kind: RejectionKind::CallerAllowance,
            key: None,
        }],
        Vec::new(),
    );
    assert!(matches!(
        reserve(&state, limits(2, 100), &invalid).err(),
        Some(ReservationError::InvalidLimit {
            cause: PolicyError::MaxKeys,
            ..
        })
    ));

    // The refused configurations reserved nothing: exactly the remaining room still fits, in
    // the mode it was refused in, while observed limits use their own pool.
    let fits = Policy::new(
        vec![local_with_keys("large", "1", "40")],
        vec![local_with_keys("observed", "1", "100"), global("shared")],
    );
    let _next = reserve(&state, limits(2, 100), &fits).unwrap().activate();
    Harness::new(&state, NoStore, &active)
        .send("a")
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_reserved_limit_keeps_its_room_before_its_first_request() {
    let state = RateLimitState::new(limits(1, 100)).unwrap();
    let configured = Policy::new(vec![global("configured")], Vec::new());
    let _lease = reserve(&state, limits(1, 100), &configured)
        .unwrap()
        .activate();

    // Even an hour later, a limit the configuration does not list cannot take its room.
    tokio::time::advance(Duration::from_secs(3600)).await;
    let dynamic = Policy::new(vec![global("dynamic")], Vec::new());
    let error = Harness::new(&state, FakeStore::default(), &dynamic)
        .rejected("a")
        .await;
    assert!(matches!(error, RateLimitError::StateCapacityExceeded));
    Harness::new(&state, FakeStore::default(), &configured)
        .send("a")
        .await
        .unwrap();
}

#[tokio::test(start_paused = true)]
async fn dropping_a_reservation_releases_it() {
    let state = RateLimitState::new(limits(1, 100)).unwrap();
    let first = Policy::new(vec![global("first")], Vec::new());
    let second = Policy::new(vec![global("second")], Vec::new());

    let reservation = reserve(&state, limits(1, 100), &first).unwrap();
    assert!(reserve(&state, limits(1, 100), &second).is_err());
    drop(reservation);
    let _lease = reserve(&state, limits(1, 100), &second).unwrap().activate();
}

#[tokio::test(start_paused = true)]
async fn a_released_configuration_frees_its_state_once_its_spend_refills() {
    let state = RateLimitState::new(limits(1, 100)).unwrap();
    let old = Policy::new(vec![local("old", "1")], Vec::new());
    let old_lease = reserve(&state, limits(1, 100), &old).unwrap().activate();
    Harness::new(&state, NoStore, &old).send("a").await.unwrap();
    drop(old_lease);

    // The old limit's spend is still live, so the new configuration does not fit yet, and a
    // configuration bringing the old limit back continues its spent budget.
    let new = Policy::new(vec![local("new", "1")], Vec::new());
    assert!(reserve(&state, limits(1, 100), &new).is_err());
    let back = reserve(&state, limits(1, 100), &old).unwrap().activate();
    Harness::new(&state, NoStore, &old).rejected("a").await;
    drop(back);

    tokio::time::advance(Duration::from_secs(60)).await;
    let _lease = reserve(&state, limits(1, 100), &new).unwrap().activate();
}

#[tokio::test(start_paused = true)]
async fn activating_a_changed_max_keys_keeps_spend_and_reserves_only_the_new_bound() {
    let state = RateLimitState::new(limits(16, 10)).unwrap();
    let small = Policy::new(vec![local_with_keys("single", "1", "4")], Vec::new());
    let _small = reserve(&state, limits(16, 10), &small).unwrap().activate();
    Harness::new(&state, NoStore, &small)
        .send("a")
        .await
        .unwrap();

    // Growing to 10 keys reserves the difference, which leaves no room for another key.
    let large = Policy::new(vec![local_with_keys("single", "1", "10")], Vec::new());
    let too_large = Policy::new(
        vec![
            local_with_keys("single", "1", "10"),
            local_with_keys("other", "1", "1"),
        ],
        Vec::new(),
    );
    assert!(reserve(&state, limits(16, 10), &too_large).is_err());
    let _large = reserve(&state, limits(16, 10), &large).unwrap().activate();
    Harness::new(&state, NoStore, &large).rejected("a").await;

    // Shrinking to 2 keys keeps the spend too, and frees the other 8 keys once active.
    let shrunk = Policy::new(
        vec![
            local_with_keys("single", "1", "2"),
            local_with_keys("other", "1", "8"),
        ],
        Vec::new(),
    );
    assert!(reserve(&state, limits(16, 10), &shrunk).is_err());
    let shrink = Policy::new(vec![local_with_keys("single", "1", "2")], Vec::new());
    let _shrink = reserve(&state, limits(16, 10), &shrink).unwrap().activate();
    let _shrunk = reserve(&state, limits(16, 10), &shrunk).unwrap().activate();
    Harness::new(&state, NoStore, &shrunk).rejected("a").await;
}

#[tokio::test(start_paused = true)]
async fn state_limits_change_when_a_configuration_activates() {
    let state = RateLimitState::new(limits(16, 10)).unwrap();
    let policy = Policy::new(vec![local_with_keys("single", "1", "8")], Vec::new());
    let _lease = reserve(&state, limits(16, 10), &policy).unwrap().activate();
    Harness::new(&state, NoStore, &policy)
        .send("a")
        .await
        .unwrap();

    // A bound below what is reserved is refused.
    assert!(matches!(
        reserve(&state, limits(16, 5), &policy).err(),
        Some(ReservationError::StateCapacityExceeded {
            mode: Mode::Enforce
        })
    ));
    assert!(matches!(
        reserve(&state, limits(0, 10), &policy).err(),
        Some(ReservationError::StateLimits(_))
    ));

    // A larger bound makes room for more without resetting existing budgets.
    let more = Policy::new(
        vec![
            local_with_keys("single", "1", "8"),
            local_with_keys("other", "1", "12"),
        ],
        Vec::new(),
    );
    let _more = reserve(&state, limits(16, 20), &more).unwrap().activate();
    let error = Harness::new(&state, NoStore, &more).rejected("a").await;
    assert_eq!(rejected_names(&error), ["single"]);
}

#[tokio::test(start_paused = true)]
async fn a_pending_smaller_bound_limits_new_state_until_it_is_dropped() {
    let state = RateLimitState::new(limits(16, 100)).unwrap();
    let configured = Policy::new(vec![global("configured")], Vec::new());
    let reservation = reserve(&state, limits(1, 100), &configured).unwrap();

    // Whichever configuration ends up active, the state must fit it, so while the one-generation
    // configuration is pending no request can add a second generation.
    let dynamic = Policy::new(vec![global("dynamic")], Vec::new());
    let mut harness = Harness::new(&state, FakeStore::default(), &dynamic);
    let error = harness.rejected("a").await;
    assert!(matches!(error, RateLimitError::StateCapacityExceeded));

    drop(reservation);
    harness.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_unanswered_global_limit_applies_its_unavailable_policy() {
    let policy = Policy::new(
        vec![
            global("allow"),
            limit(
                "deny",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
            limit(
                "fallback",
                "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 100 } } }",
            ),
        ],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), NoStore, &policy);

    let first = harness.rejected("a").await;
    let second = harness.rejected("a").await;

    assert!(matches!(first, RateLimitError::StoreUnavailable { .. }));
    assert_eq!(rejected_names(&first), ["deny"]);
    // The fallback's one-request local budget was spent by the first request.
    assert_eq!(rejected_names(&second), ["deny", "fallback"]);
    let reasons: Vec<_> = second.rejections().unwrap().iter().collect();
    assert!(
        reasons
            .iter()
            .all(|rejection| rejection.decided_by() == DecidedBy::Fallback)
    );
    assert!(matches!(
        reasons[0].reason(),
        RejectionReason::StoreUnavailable(_)
    ));
    assert!(matches!(
        reasons[1].reason(),
        RejectionReason::QuotaExhausted { .. }
    ));
}

#[tokio::test(start_paused = true)]
async fn a_failed_store_answer_is_distinguished_from_a_quota_rejection() {
    let store = FakeStore::default()
        .answer("failed", Answer::Fail)
        .answer("exhausted", Answer::Reject);
    let policy = Policy::new(
        vec![
            limit(
                "failed",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
            limit(
                "exhausted",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
        ],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), store, &policy);

    let error = harness.rejected("a").await;

    let rejections: Vec<_> = error.rejections().unwrap().iter().collect();
    assert_eq!(rejections[0].decided_by(), DecidedBy::Fallback);
    assert_eq!(rejections[1].decided_by(), DecidedBy::Global);
    assert!(matches!(
        rejections[1].reason(),
        RejectionReason::QuotaExhausted { .. }
    ));
}

#[tokio::test(start_paused = true)]
async fn rejections_render_with_their_status_and_retry_after() {
    let mut capacity = local("capacity", "1");
    capacity.kind = RejectionKind::ServiceCapacity;
    let cases = [
        (local("caller", "1"), StatusCode::TOO_MANY_REQUESTS),
        (capacity, StatusCode::SERVICE_UNAVAILABLE),
    ];

    for (limit, status) in cases {
        let policy = Policy::new(vec![limit], Vec::new());
        let harness = Harness::new(&state(), NoStore, &policy);
        let mut service = ErrorLayer::new().layer(harness.service);
        let request = || {
            Request::builder()
                .header(CLIENT_HEADER, "a")
                .body(())
                .unwrap()
        };
        service
            .ready()
            .await
            .unwrap()
            .call(request())
            .await
            .unwrap();

        let response = service
            .ready()
            .await
            .unwrap()
            .call(request())
            .await
            .unwrap();

        assert_eq!(response.status(), status);
        // One request per minute: the next unit returns 60 seconds after the admission.
        assert_eq!(response.headers()["retry-after"], "60");
    }
}

/// A Redis Cluster script runner that times out every call holding a budget of one failing
/// client key, admits everything else with the reply of an untouched 10-per-minute budget, and
/// records how many keys each call carried.
#[derive(Clone)]
struct FaultRunner {
    failing_tag: String,
    calls: Arc<Mutex<Vec<usize>>>,
}

impl FaultRunner {
    fn failing(client: &str) -> Self {
        Self {
            failing_tag: format!(
                "{{x{}}}",
                client
                    .bytes()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            ),
            calls: Arc::default(),
        }
    }

    /// The number of keys in each script call so far.
    fn calls(&self) -> Vec<usize> {
        self.calls.lock().unwrap().clone()
    }
}

impl RedisScriptRunner for FaultRunner {
    fn is_cluster(&self) -> bool {
        true
    }

    fn run(
        &self,
        keys: Vec<String>,
        _args: Vec<bytes::Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        self.calls.lock().unwrap().push(keys.len());
        let fails = keys.iter().any(|key| key.ends_with(&self.failing_tag));
        let reply = if fails {
            // The script may have run; only its reply is lost.
            Err(Elapsed::new().into())
        } else {
            let admitted = ["ok", "1", "9", "6000000", "0"]
                .map(|field| ScriptReply::Bulk(bytes::Bytes::from_static(field.as_bytes())));
            let entry = ScriptReply::Array(admitted.to_vec());
            Ok(ScriptReply::Array(vec![entry; keys.len()]))
        };
        std::future::ready(reply)
    }
}

/// A circuit around `checks` that opens on the first failed call and stays open for a minute.
fn circuit<S>(checks: S) -> CircuitBreakerService<AnyStoreError, S> {
    let config: CircuitBreakerConfig =
        parse_config_with_vars("{ consecutive_failures: 1, open_duration: 60s }", &[]).unwrap();
    CircuitBreakerLayer::new("rate-limit-store", config, classifiers::any_store_error())
        .layer(checks)
}

/// The store error behind a limit the store could not answer and whose policy denied it.
fn denial_cause<'e>(error: &'e RateLimitError, name: &str) -> &'e StoreError {
    let rejection = error
        .rejections()
        .expect("budgets were checked")
        .iter()
        .find(|rejection| rejection.name().as_str() == name)
        .expect("the limit rejected");
    match rejection.reason() {
        RejectionReason::StoreUnavailable(cause) => cause,
        other => panic!("expected a store denial, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn each_unavailable_policy_applies_on_a_timeout_and_then_on_the_open_circuit() {
    let runner = FaultRunner::failing("a");
    let store = circuit(RedisGlobalCheck::new(
        runner.clone(),
        Namespace::new("test").unwrap(),
    ));
    let policy = Policy::new(
        vec![
            global("allow"),
            limit(
                "deny",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
            limit(
                "fallback",
                "global: { max: 10, per: 60s, on_unavailable: { local: { max: 2, per: 60s, max_keys: 100 } } }",
            ),
        ],
        Vec::new(),
    );
    let state = state();
    let mut harness = Harness::new(&state, store.clone(), &policy);

    // The script call times out: `deny` rejects, `allow` and the fallback admit.
    let timed_out = harness.rejected("a").await;
    assert!(matches!(timed_out, RateLimitError::StoreUnavailable { .. }));
    assert_eq!(rejected_names(&timed_out), ["deny"]);
    assert!(
        denial_cause(&timed_out, "deny")
            .source()
            .unwrap()
            .is::<Elapsed>()
    );
    assert_eq!(runner.calls(), [3]);

    // The timeout opened the circuit, so Redis is not called while each policy applies again.
    let open = harness.rejected("a").await;
    assert_eq!(rejected_names(&open), ["deny"]);
    assert!(is_circuit_open(denial_cause(&open, "deny")));
    let exhausted = harness.rejected("a").await;
    assert_eq!(rejected_names(&exhausted), ["deny", "fallback"]);
    assert_eq!(runner.calls(), [3]);

    let allow_only = Policy::new(vec![global("allow")], Vec::new());
    let mut allowed = Harness::new(&state, store, &allow_only);
    allowed.send("a").await.unwrap();
    assert_eq!(allowed.inner_calls(), 1);
    assert_eq!(runner.calls(), [3]);
}

#[tokio::test(start_paused = true)]
async fn quota_rejections_never_open_the_circuit() {
    let store = FakeStore::default().answer("shared", Answer::Reject);
    let policy = Policy::new(
        vec![limit(
            "shared",
            "global: { max: 10, per: 60s, on_unavailable: deny }",
        )],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), circuit(store.clone()), &policy);

    for _ in 0..3 {
        let error = harness.rejected("a").await;
        assert!(matches!(
            error,
            RateLimitError::CallerAllowanceExceeded { .. }
        ));
    }
    assert_eq!(store.batches().len(), 3);

    // A failure does open it: the next request is denied without reaching the store.
    let store = store.answer("shared", Answer::Fail);
    harness.rejected("a").await;
    let error = harness.rejected("a").await;
    assert!(is_circuit_open(denial_cause(&error, "shared")));
    assert_eq!(store.batches().len(), 4);
}

#[tokio::test(start_paused = true)]
async fn a_failed_cluster_slot_group_applies_unavailable_policies_only_to_its_own_limits() {
    let runner = FaultRunner::failing("products");
    let deny = "global: { max: 10, per: 60s, on_unavailable: deny }";
    let policy = Policy::new(
        vec![
            limit("per_client", deny),
            limit("per_service", deny).keyed("products"),
        ],
        Vec::new(),
    );
    let mut harness = Harness::new(
        &state(),
        circuit(RedisGlobalCheck::new(
            runner.clone(),
            Namespace::new("test").unwrap(),
        )),
        &policy,
    );

    let error = harness.rejected("a").await;

    // The client's budget and the service's budget are in different slots, so each had its
    // own script call, and only the failed one's limit applied its policy.
    assert_eq!(runner.calls(), [1, 1]);
    assert_eq!(rejected_names(&error), ["per_service"]);
    assert!(
        denial_cause(&error, "per_service")
            .source()
            .unwrap()
            .is::<Elapsed>()
    );

    // The partly failed call counted as one failure against the circuit, which is now open.
    let error = harness.rejected("a").await;
    assert_eq!(rejected_names(&error), ["per_client", "per_service"]);
    assert_eq!(runner.calls(), [1, 1]);
}

#[tokio::test(start_paused = true)]
async fn a_check_whose_outcome_is_unknown_is_never_sent_again() {
    let runner = FaultRunner::failing("a");
    let policy = Policy::new(
        vec![limit(
            "shared",
            "global: { max: 10, per: 60s, on_unavailable: { local: { max: 5, per: 60s, max_keys: 100 } } }",
        )],
        Vec::new(),
    );
    let mut harness = Harness::new(
        &state(),
        RedisGlobalCheck::new(runner.clone(), Namespace::new("test").unwrap()),
        &policy,
    );

    for _ in 0..3 {
        harness.send("a").await.unwrap();
    }

    // Without a circuit every request reaches Redis, but each check is sent once.
    assert_eq!(runner.calls(), [1, 1, 1]);
}

#[tokio::test(start_paused = true)]
async fn a_fallback_keeps_its_spend_when_only_the_global_rate_changes() {
    let state = state();
    let with_rates = |global: &str, fallback: &str| {
        let yaml = indoc! {"
            global:
              max: ${env.GLOBAL}
              per: 60s
              on_unavailable:
                local:
                  max: ${env.FALLBACK}
                  per: 60s
                  max_keys: 100
        "};
        Policy::new(
            vec![limit_with(
                "shared",
                yaml,
                &[("GLOBAL", global), ("FALLBACK", fallback)],
            )],
            Vec::new(),
        )
    };
    let mut before = Harness::new(&state, NoStore, &with_rates("10", "1"));
    before.send("a").await.unwrap();

    // With no store, only the fallback can reject: its one request is still spent.
    let mut faster = Harness::new(&state, NoStore, &with_rates("20", "1"));
    faster.rejected("a").await;

    // A different fallback rate is a different budget.
    let mut larger_fallback = Harness::new(&state, NoStore, &with_rates("20", "2"));
    larger_fallback.send("a").await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn an_observed_limit_the_store_cannot_answer_never_rejects() {
    let policy = Policy::new(
        Vec::new(),
        vec![
            limit(
                "observed_deny",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
            limit(
                "observed_fallback",
                "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 100 } } }",
            ),
        ],
    );
    let mut harness = Harness::new(&state(), NoStore, &policy);

    for _ in 0..3 {
        harness.send("a").await.unwrap();
    }

    assert_eq!(harness.inner_calls(), 3);
}

#[tokio::test(start_paused = true)]
async fn each_enforced_check_is_counted_with_its_decision_and_error() {
    let ctx = TelemetryContext::new();
    let mut capacity = local("capacity", "1");
    capacity.kind = RejectionKind::ServiceCapacity;
    capacity.policy_class = "account";
    // A class the layer does not allow records as `other`.
    let mut shared = global("shared");
    shared.policy_class = "tenant-7";
    let store = FakeStore::default()
        .answer("exhausted", Answer::Reject)
        .answer("allow", Answer::Fail)
        .answer("deny", Answer::Fail)
        .answer("fallback", Answer::Fail);
    let policy = Policy::new(
        vec![
            local("caller", "1"),
            capacity,
            shared,
            global("exhausted"),
            global("allow"),
            limit(
                "deny",
                "global: { max: 10, per: 60s, on_unavailable: deny }",
            ),
            limit(
                "fallback",
                "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 100 } } }",
            ),
        ],
        vec![local("observed", "1")],
    );
    let mut harness = Harness::new(&state(), store, &policy);

    // The first request spends every one-request budget; the second finds them exhausted.
    harness.rejected("a").await;
    harness.rejected("a").await;

    assert_metrics_snapshot!(ctx, @r#"
    - name: apollo.qos.rate_limit.key.count
      description: Entries currently held in local quota maps
      unit: "{key}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
            value: 1
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
            value: 2
          - attributes:
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
            value: 1
        is_monotonic: false
        temporality: Cumulative
    - name: apollo.qos.rate_limit.observations
      description: Number of observed rate-limit checks and failures to resolve observed limits
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_allow
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: local
            value: 1
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_reject
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: local
            value: 1
        is_monotonic: true
        temporality: Cumulative
    - name: apollo.qos.rate_limit.requests
      description: Number of enforced rate-limit checks and failures to resolve enforced limits
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.error.code: "rate_limit::exceeded"
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: rejected
              error.type: quota_exhausted
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.error.code: "rate_limit::unavailable"
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: store_unavailable
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: rejected
              error.type: store_unavailable
            value: 2
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: accepted
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: store_unavailable
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: accepted
            value: 2
          - attributes:
              apollo.qos.rate_limit.decided_by: global
              apollo.qos.rate_limit.error.code: "rate_limit::exceeded"
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: rejected
              error.type: quota_exhausted
            value: 2
          - attributes:
              apollo.qos.rate_limit.decided_by: global
              apollo.qos.rate_limit.policy_class: other
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: global
              apollo.qos.rate_limit.status: accepted
            value: 2
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.error.code: "rate_limit::capacity_exceeded"
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: local
              apollo.qos.rate_limit.status: rejected
              error.type: capacity_exhausted
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.error.code: "rate_limit::exceeded"
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: local
              apollo.qos.rate_limit.status: rejected
              error.type: quota_exhausted
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: local
              apollo.qos.rate_limit.status: accepted
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: local
              apollo.qos.rate_limit.status: accepted
            value: 1
        is_monotonic: true
        temporality: Cumulative
    "#);
}

#[tokio::test(start_paused = true)]
async fn each_observed_check_is_counted_with_what_it_would_decide() {
    let ctx = TelemetryContext::new();
    let store = FakeStore::default()
        .answer("exhausted", Answer::Reject)
        .answer("allow", Answer::Fail)
        .answer("deny", Answer::Fail)
        .answer("fallback", Answer::Fail);
    let observed = vec![
        local("local", "1"),
        global("shared"),
        global("exhausted"),
        global("allow"),
        limit(
            "deny",
            "global: { max: 10, per: 60s, on_unavailable: deny }",
        ),
        limit(
            "fallback",
            "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 100 } } }",
        ),
    ];
    let mut harness = Harness::new(&state(), store, &Policy::new(Vec::new(), observed));

    // Observed limits never reject: the second request finds the one-request budgets exhausted.
    harness.send("a").await.unwrap();
    harness.send("a").await.unwrap();

    // An observed list that cannot be resolved is counted once, and enforcement goes on.
    let failing = Policy::new(Vec::new(), vec![local("local", "1")]).failing(Mode::Observe);
    Harness::new(&state(), NoStore, &failing)
        .send("a")
        .await
        .unwrap();

    assert_metrics_snapshot!(ctx, @r#"
    - name: apollo.qos.rate_limit.key.count
      description: Entries currently held in local quota maps
      unit: "{key}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
            value: 2
        is_monotonic: false
        temporality: Cumulative
    - name: apollo.qos.rate_limit.observations
      description: Number of observed rate-limit checks and failures to resolve observed limits
      unit: "{request}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.error.code: "policy::unavailable"
              apollo.qos.rate_limit.observation.outcome: cannot_evaluate
              apollo.qos.rate_limit.reason: callback_error
              error.type: callback_error
            value: 1
          - attributes:
              apollo.qos.rate_limit.error.code: "rate_limit::unavailable"
              apollo.qos.rate_limit.observation.fallback_outcome: would_allow
              apollo.qos.rate_limit.observation.outcome: cannot_evaluate
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: store_unavailable
              apollo.qos.rate_limit.scope: global
              error.type: store_unavailable
            value: 3
          - attributes:
              apollo.qos.rate_limit.error.code: "rate_limit::unavailable"
              apollo.qos.rate_limit.observation.fallback_outcome: would_reject
              apollo.qos.rate_limit.observation.outcome: cannot_evaluate
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: store_unavailable
              apollo.qos.rate_limit.scope: global
              error.type: store_unavailable
            value: 3
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_allow
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: global
            value: 2
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_allow
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: admitted
              apollo.qos.rate_limit.scope: local
            value: 1
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_reject
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: global
            value: 2
          - attributes:
              apollo.qos.rate_limit.observation.outcome: would_reject
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.reason: quota_exhausted
              apollo.qos.rate_limit.scope: local
            value: 1
        is_monotonic: true
        temporality: Cumulative
    "#);
}

#[tokio::test(start_paused = true)]
async fn each_decision_has_a_span_with_its_limit_and_budget() {
    let ctx = TelemetryContext::new();
    let store = FakeStore::default()
        .answer("exhausted", Answer::Reject)
        .answer("fallback", Answer::Fail);
    let mut capacity = global("exhausted");
    capacity.kind = RejectionKind::ServiceCapacity;
    let observed = limit(
        "fallback",
        "global: { max: 10, per: 60s, on_unavailable: { local: { max: 1, per: 60s, max_keys: 100 } } }",
    );
    let policy = Policy::new(vec![local("caller", "2"), capacity], vec![observed]);
    let mut harness = Harness::new(&state(), store, &policy);

    harness.rejected("a").await;

    // Every span of a request covers its whole evaluation.
    let spans = ctx.spans();
    assert_eq!(spans.len(), 3);
    assert!(
        spans.iter().all(
            |span| span.start_time == spans[0].start_time && span.end_time == spans[0].end_time
        )
    );
    assert_spans_snapshot!(ctx, @r#"
    - name: apollo.qos.rate_limit
      span_kind: Internal
      is_sampled: true
      attributes:
        apollo.qos.rate_limit.decided_by: local
        apollo.qos.rate_limit.limit: "2"
        apollo.qos.rate_limit.mode: enforce
        apollo.qos.rate_limit.name: caller
        apollo.qos.rate_limit.period: "60"
        apollo.qos.rate_limit.policy_class: edge
        apollo.qos.rate_limit.rate_class: default
        apollo.qos.rate_limit.reason: admitted
        apollo.qos.rate_limit.rejection_kind: caller_allowance
        apollo.qos.rate_limit.remaining: "1"
        apollo.qos.rate_limit.reset_after: "30"
        apollo.qos.rate_limit.scope: local
        apollo.qos.rate_limit.status: accepted
    - name: apollo.qos.rate_limit
      span_kind: Internal
      is_sampled: true
      attributes:
        apollo.qos.rate_limit.decided_by: global
        apollo.qos.rate_limit.error.code: "rate_limit::capacity_exceeded"
        apollo.qos.rate_limit.limit: "10"
        apollo.qos.rate_limit.mode: enforce
        apollo.qos.rate_limit.name: exhausted
        apollo.qos.rate_limit.period: "60"
        apollo.qos.rate_limit.policy_class: edge
        apollo.qos.rate_limit.rate_class: default
        apollo.qos.rate_limit.reason: quota_exhausted
        apollo.qos.rate_limit.rejection_kind: service_capacity
        apollo.qos.rate_limit.remaining: "0"
        apollo.qos.rate_limit.reset_after: "60"
        apollo.qos.rate_limit.scope: global
        apollo.qos.rate_limit.status: rejected
        error.type: capacity_exhausted
      status: "Error: capacity_exhausted"
    - name: apollo.qos.rate_limit
      span_kind: Internal
      is_sampled: true
      attributes:
        apollo.qos.rate_limit.error.code: "rate_limit::unavailable"
        apollo.qos.rate_limit.limit: "1"
        apollo.qos.rate_limit.mode: observe
        apollo.qos.rate_limit.name: fallback
        apollo.qos.rate_limit.observation.fallback_outcome: would_allow
        apollo.qos.rate_limit.observation.outcome: cannot_evaluate
        apollo.qos.rate_limit.period: "60"
        apollo.qos.rate_limit.policy_class: edge
        apollo.qos.rate_limit.rate_class: default
        apollo.qos.rate_limit.reason: store_unavailable
        apollo.qos.rate_limit.rejection_kind: caller_allowance
        apollo.qos.rate_limit.remaining: "0"
        apollo.qos.rate_limit.reset_after: "60"
        apollo.qos.rate_limit.scope: global
        error.type: store_unavailable
      status: "Error: store_unavailable"
    "#);
}

#[tokio::test(start_paused = true)]
async fn a_failed_list_has_one_span_without_limit_fields() {
    let ctx = TelemetryContext::new();
    let enforced = Policy::new(vec![local("limit", "1")], Vec::new()).failing(Mode::Enforce);
    Harness::new(&state(), NoStore, &enforced)
        .rejected_error("a")
        .await;
    let observed = Policy::new(Vec::new(), vec![local("limit", "1")]).failing(Mode::Observe);
    Harness::new(&state(), NoStore, &observed)
        .send("a")
        .await
        .unwrap();

    assert_spans_snapshot!(ctx, @r#"
    - name: apollo.qos.rate_limit
      span_kind: Internal
      is_sampled: true
      attributes:
        apollo.qos.rate_limit.error.code: "policy::unavailable"
        apollo.qos.rate_limit.mode: enforce
        apollo.qos.rate_limit.reason: callback_error
        apollo.qos.rate_limit.status: rejected
        error.type: callback_error
      status: "Error: callback_error"
    - name: apollo.qos.rate_limit
      span_kind: Internal
      is_sampled: true
      attributes:
        apollo.qos.rate_limit.error.code: "policy::unavailable"
        apollo.qos.rate_limit.mode: observe
        apollo.qos.rate_limit.observation.outcome: cannot_evaluate
        apollo.qos.rate_limit.reason: callback_error
        error.type: callback_error
      status: "Error: callback_error"
    "#);
}

const STORE_DURATION: &str = "apollo.qos.rate_limit.store.duration";
const STORE_SPAN: &str = "apollo.qos.rate_limit.store";

#[tokio::test(start_paused = true)]
async fn each_forwarded_batch_is_measured_once_and_a_refused_batch_not_at_all() {
    let ctx = TelemetryContext::new();
    let runner = FaultRunner::failing("b");
    let store = circuit(RedisGlobalCheck::new(
        runner.clone(),
        Namespace::new("test").unwrap(),
    ));
    // Two limits in different hash slots, so each batch makes two script calls.
    let policy = Policy::new(
        vec![global("per_client"), global("shared").keyed("service")],
        Vec::new(),
    );
    let mut harness = Harness::new(&state(), store, &policy);

    harness.send("a").await.unwrap();
    // One slot group times out; the other still answers.
    harness.send("b").await.unwrap();
    // The circuit is open, so this batch is never forwarded.
    harness.send("a").await.unwrap();

    assert_eq!(runner.calls().len(), 4);
    assert_metric!(ctx, STORE_DURATION, count: 1, !"error.type");
    assert_metric!(ctx, STORE_DURATION, count: 1, "error.type" = "timeout");
    let spans = ctx.spans();
    assert_eq!(
        spans.iter().filter(|span| span.name == STORE_SPAN).count(),
        2
    );
    assert_span!(
        ctx,
        STORE_SPAN,
        !"error.type",
        !"apollo.qos.rate_limit.policy_class"
    );
    assert_span!(
        ctx,
        STORE_SPAN,
        status = opentelemetry::trace::Status::Error { .. },
        "error.type" = "timeout",
    );
}

/// A script runner whose calls never complete.
struct StalledRunner;

impl RedisScriptRunner for StalledRunner {
    fn is_cluster(&self) -> bool {
        false
    }

    fn run(
        &self,
        _keys: Vec<String>,
        _args: Vec<bytes::Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send {
        std::future::pending()
    }
}

#[tokio::test(start_paused = true)]
async fn a_batch_dropped_before_it_completes_is_measured_as_cancelled() {
    let ctx = TelemetryContext::new();
    let policy = Policy::new(vec![global("shared")], Vec::new());
    let mut harness = Harness::new(
        &state(),
        RedisGlobalCheck::new(StalledRunner, Namespace::new("test").unwrap()),
        &policy,
    );

    let abandoned = tokio::time::timeout(Duration::from_secs(1), harness.send("a")).await;

    assert!(abandoned.is_err());
    assert_metric!(ctx, STORE_DURATION, count: 1, "error.type" = "cancelled");
    assert_span!(
        ctx,
        STORE_SPAN,
        status = opentelemetry::trace::Status::Error { .. },
        "error.type" = "cancelled",
    );
}

/// Snapshot the recorded metrics named in `names`.
macro_rules! assert_named_metrics_snapshot {
    ($ctx:expr, $names:expr, @$snapshot:literal) => {{
        let names: &[&str] = &$names;
        let mut metrics: Vec<_> = $ctx
            .metrics()
            .iter()
            .flat_map(|metrics| apollo_opentelemetry_test::private::ResourceMetrics::from(metrics).metrics)
            .filter(|metric| names.contains(&metric.name.as_str()))
            .collect();
        metrics.sort_by(|a, b| a.name.cmp(&b.name));
        insta::assert_yaml_snapshot!(metrics, @$snapshot);
    }};
}

const MAX: &str = "apollo.qos.rate_limit.max";
const PERIOD: &str = "apollo.qos.rate_limit.period";
const KEY_COUNT: &str = "apollo.qos.rate_limit.key.count";
const EVICTIONS: &str = "apollo.qos.rate_limit.evictions";

/// A global limit of `max` requests a minute whose fallback admits five.
fn shared_with_fallback(max: &str) -> Limit {
    let yaml = indoc! {"
        global:
          max: ${env.MAX}
          per: 60s
          on_unavailable: { local: { max: 5, per: 60s, max_keys: 10 } }
    "};
    limit_with("shared", yaml, &[("MAX", max)])
}

#[tokio::test(start_paused = true)]
async fn configured_budgets_and_local_state_are_observed_across_a_reload() {
    let ctx = TelemetryContext::new();
    let state = state();
    let per_client = |max_keys| {
        let mut limit = local_with_keys("per_client", "1", max_keys);
        limit.policy_class = "account";
        limit
    };
    let before = Policy::new(
        vec![per_client("20"), shared_with_fallback("10")],
        vec![local("candidate", "2")],
    );
    let old = reserve(&state, limits(16, 10_000), &before)
        .unwrap()
        .activate();

    // Twenty clients fill the enforced and observed local maps; the fallback map stays idle but
    // its budget is still reported. A client spending again replaces its budget, which is not an
    // eviction.
    let mut harness = Harness::new(&state, FakeStore::default(), &before);
    for client in 0..20 {
        harness.send(&client.to_string()).await.unwrap();
    }
    harness.rejected("0").await;
    assert_named_metrics_snapshot!(ctx, [MAX, PERIOD, KEY_COUNT, EVICTIONS], @r#"
    - name: apollo.qos.rate_limit.key.count
      description: Entries currently held in local quota maps
      unit: "{key}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
            value: 20
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
            value: 0
          - attributes:
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
            value: 20
        is_monotonic: false
        temporality: Cumulative
    - name: apollo.qos.rate_limit.max
      description: Configured maximum allowance for one quota key
      unit: "{request}"
      data:
        type: Gauge
        data_points:
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 5
          - attributes:
              apollo.qos.rate_limit.decided_by: global
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 10
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 2
    - name: apollo.qos.rate_limit.period
      description: "Configured full-refill period of one quota key's allowance"
      unit: s
      data:
        type: Gauge
        data_points:
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 60
          - attributes:
              apollo.qos.rate_limit.decided_by: global
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 60
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 60
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 60
    "#);

    // The reload shrinks the local map, which forgets fifteen clients' spend, and raises the
    // shared rate. While both configurations are active their shared rates conflict, so
    // neither is reported.
    let after = Policy::new(
        vec![per_client("5"), shared_with_fallback("20")],
        Vec::new(),
    );
    let new = reserve(&state, limits(16, 10_000), &after)
        .unwrap()
        .activate();
    assert_named_metrics_snapshot!(ctx, [MAX, KEY_COUNT, EVICTIONS], @r#"
    - name: apollo.qos.rate_limit.evictions
      description: Live quota entries evicted before their spend expired
      unit: "{eviction}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
            value: 15
        is_monotonic: true
        temporality: Cumulative
    - name: apollo.qos.rate_limit.key.count
      description: Entries currently held in local quota maps
      unit: "{key}"
      data:
        type: Sum
        data_points:
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
            value: 5
          - attributes:
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
            value: 0
          - attributes:
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
            value: 20
        is_monotonic: false
        temporality: Cumulative
    - name: apollo.qos.rate_limit.max
      description: Configured maximum allowance for one quota key
      unit: "{request}"
      data:
        type: Gauge
        data_points:
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 5
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 1
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: observe
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 2
    "#);

    // Once the old configuration stops serving, only the new rates remain.
    drop(old);
    assert_named_metrics_snapshot!(ctx, [MAX], @r#"
    - name: apollo.qos.rate_limit.max
      description: Configured maximum allowance for one quota key
      unit: "{request}"
      data:
        type: Gauge
        data_points:
          - attributes:
              apollo.qos.rate_limit.decided_by: fallback
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 5
          - attributes:
              apollo.qos.rate_limit.decided_by: global
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: edge
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: global
            value: 20
          - attributes:
              apollo.qos.rate_limit.decided_by: local
              apollo.qos.rate_limit.mode: enforce
              apollo.qos.rate_limit.policy_class: account
              apollo.qos.rate_limit.rate_class: default
              apollo.qos.rate_limit.scope: local
            value: 1
    "#);
    drop(new);
}
