//! The multi-limit rate-limit layer, through its public API.

use apollo_errors::tower_http::ErrorLayer;
use apollo_qos::rate_limit::Decision;
use apollo_qos::rate_limit::QuotaSnapshot;
use apollo_qos::rate_limit::config::LimitConfig;
use apollo_qos::rate_limit::config::Mode;
use apollo_qos::rate_limit::config::StateLimits;
use apollo_qos::rate_limit::layer::DecidedBy;
use apollo_qos::rate_limit::layer::PolicyError;
use apollo_qos::rate_limit::layer::RateLimitError;
use apollo_qos::rate_limit::layer::RateLimitLayer;
use apollo_qos::rate_limit::layer::RateLimitState;
use apollo_qos::rate_limit::layer::RejectionKind;
use apollo_qos::rate_limit::layer::RejectionReason;
use apollo_qos::rate_limit::layer::ResolvedLimit;
use apollo_qos::rate_limit::store::ClientKey;
use apollo_qos::rate_limit::store::LimitCheck;
use apollo_qos::rate_limit::store::Namespace;
use apollo_qos::rate_limit::store::NoStore;
use apollo_qos::rate_limit::store::ProtocolError;
use apollo_qos::rate_limit::store::ScopedLimitName;
use apollo_qos::rate_limit::store::StoreError;
use http::Request;
use http::Response;
use http::StatusCode;
use indoc::indoc;
use std::collections::HashMap;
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
use tower::util::BoxCloneService;

mod common;
use common::parse_config_with_vars;

const CLIENT_HEADER: &str = "x-client-id";

/// One limit a [`Policy`] applies to every request, counted against the request's client.
#[derive(Clone)]
struct Limit {
    name: &'static str,
    config: LimitConfig,
    kind: RejectionKind,
}

/// A limit named `name`, parsed from its YAML configuration with `${env.NAME}` variables.
fn limit_with(name: &'static str, yaml: &str, vars: &[(&str, &str)]) -> Limit {
    Limit {
        name,
        config: parse_config_with_vars(yaml, vars).expect("valid limit configuration"),
        kind: RejectionKind::CallerAllowance,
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
    calls: Arc<Mutex<Vec<Mode>>>,
}

impl Policy {
    fn new(enforce: Vec<Limit>, observe: Vec<Limit>) -> Self {
        Self {
            enforce,
            observe,
            calls: Arc::default(),
        }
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
                        key.clone(),
                        limit.config.clone(),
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
        let layer =
            RateLimitLayer::new(state.clone(), store, move |request: &Request<()>, mode| {
                policy.resolve(request, mode)
            });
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
