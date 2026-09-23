//! Conformance checks for [`RedisScriptRunner`] implementations against a real Redis.
//!
//! Every script runner should pass [`run_all`] against both a single server and a Redis Cluster.
//! The checks run the crate's script through [`RedisGlobalCheck`] and inspect Redis through a
//! [`RedisAdmin`] supplied by the test. They panic on failure.
//!
//! Each check uses fresh client keys, so the suite can share a Redis with other tests.

use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::gcra::Decision;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::Namespace;
use crate::rate_limit::store::ScopedLimitName;
use crate::rate_limit::store::StoreError;
use crate::rate_limit::store::redis::GCRA_SCRIPT;
use crate::rate_limit::store::redis::RedisGlobalCheck;
use crate::rate_limit::store::redis::RedisScriptRunner;
use bytes::Bytes;
use futures::future::join_all;
use std::future::Future;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;
use tower::ServiceExt as _;

/// Direct access to the Redis a runner under test uses.
pub trait RedisAdmin: Sync {
    /// Remove every cached script from every primary, as `SCRIPT FLUSH` does.
    fn flush_scripts(&self) -> impl Future<Output = ()> + Send;

    /// Read a key's value, or `None` when the key is absent or expired.
    fn get(&self, key: &str) -> impl Future<Output = Option<Vec<u8>>> + Send;
}

/// Run every conformance check. `new_runner` must return independent runners, as separate
/// instances of an application would have, that all use `namespace`.
pub async fn run_all<R, A>(
    new_runner: impl Fn() -> R,
    admin: &A,
    namespace: &Namespace,
    cluster: bool,
) where
    R: RedisScriptRunner,
    A: RedisAdmin,
{
    reports_its_topology(new_runner(), cluster);
    decides_bursts_with_the_redis_clock(new_runner()).await;
    writes_each_key_under_the_namespace_once(new_runner(), admin, namespace).await;
    recovers_from_a_missing_script(new_runner(), admin).await;
    preserves_terminal_script_errors(new_runner()).await;
    returns_grouped_results_in_request_order(new_runner()).await;
    never_over_admits_across_instances(&new_runner).await;
    expires_state_after_its_arrival_time(new_runner(), admin, namespace).await;
}

/// `is_cluster` reports the Redis topology.
pub fn reports_its_topology<R: RedisScriptRunner>(runner: R, cluster: bool) {
    assert_eq!(
        runner.is_cluster(),
        cluster,
        "is_cluster reports the topology"
    );
}

/// A burst of three per hour admits three calls, then rejects with a retry delay of at most a
/// third of an hour, using the Redis clock.
pub async fn decides_bursts_with_the_redis_clock<R: RedisScriptRunner>(runner: R) {
    let service = RedisGlobalCheck::new(runner);
    let check = check("burst", 3, Duration::from_secs(3600), &unique_key());
    for expected_remaining in [2, 1, 0] {
        let decision = decide(&service, check.clone()).await;
        assert!(decision.is_admitted(), "admits within the burst");
        assert_eq!(decision.quota().remaining, expected_remaining);
    }
    let Decision::Rejected { quota, retry_after } = decide(&service, check).await else {
        panic!("rejects once the burst is spent");
    };
    assert_eq!(quota.remaining, 0);
    assert!(quota.reset_after <= Duration::from_secs(3600));
    assert!(!retry_after.is_zero() && retry_after <= Duration::from_secs(1200));
}

/// The stored key is the check's key under the runner's namespace, applied exactly once.
pub async fn writes_each_key_under_the_namespace_once<R: RedisScriptRunner, A: RedisAdmin>(
    runner: R,
    admin: &A,
    namespace: &Namespace,
) {
    let service = RedisGlobalCheck::new(runner);
    let check = check("namespace", 5, Duration::from_secs(60), &unique_key());
    decide(&service, check.clone()).await;
    let stored = admin
        .get(&check.key().to_redis_key(namespace))
        .await
        .expect("the budget is stored under the namespaced key");
    assert!(
        stored.starts_with(b"1:"),
        "stored state uses format version 1"
    );
}

/// After the script cache is flushed, the runner loads the script and the check succeeds.
pub async fn recovers_from_a_missing_script<R: RedisScriptRunner, A: RedisAdmin>(
    runner: R,
    admin: &A,
) {
    let service = RedisGlobalCheck::new(runner);
    admin.flush_scripts().await;
    let decision = decide(
        &service,
        check("noscript", 5, Duration::from_secs(60), &unique_key()),
    )
    .await;
    assert!(decision.is_admitted(), "recovers from NOSCRIPT");
}

/// A script error reaches the caller as an error, with the script's message preserved.
pub async fn preserves_terminal_script_errors<R: RedisScriptRunner>(runner: R) {
    let check = check("terminal", 5, Duration::from_secs(60), &unique_key());
    let error = runner
        .run(
            &GCRA_SCRIPT,
            vec![check.key().clone()],
            vec![Bytes::from_static(b"2")],
        )
        .await
        .expect_err("an unsupported argument version fails");
    let chain = std::iter::successors(Some(error.as_ref() as &dyn std::error::Error), |error| {
        error.source()
    })
    .map(ToString::to_string)
    .collect::<Vec<_>>()
    .join(": ");
    assert!(
        chain.contains("rl1:"),
        "the script's error is preserved: {chain}"
    );
}

/// Checks for different clients, and so on a Cluster different slots, come back in request
/// order.
pub async fn returns_grouped_results_in_request_order<R: RedisScriptRunner>(runner: R) {
    let service = RedisGlobalCheck::new(runner);
    let checks: Vec<_> = (0..6)
        .map(|index| check("order", 10 + index, Duration::from_secs(60), &unique_key()))
        .collect();
    let results = service.oneshot(checks).await.expect("valid batch");
    let remaining: Vec<u64> = results
        .iter()
        .map(|result| decision(result).quota().remaining)
        .collect();
    assert_eq!(remaining, vec![9, 10, 11, 12, 13, 14]);
}

/// Concurrent checks of one budget from several instances admit exactly its burst.
pub async fn never_over_admits_across_instances<R: RedisScriptRunner>(new_runner: &impl Fn() -> R) {
    const BURST: u32 = 10;
    const INSTANCES: usize = 4;
    const CALLS_PER_INSTANCE: usize = 10;
    let check = check(
        "contention",
        BURST,
        Duration::from_secs(3600),
        &unique_key(),
    );
    let services: Vec<_> = (0..INSTANCES)
        .map(|_| RedisGlobalCheck::new(new_runner()))
        .collect();
    let calls = services
        .iter()
        .flat_map(|service| (0..CALLS_PER_INSTANCE).map(|_| decide(service, check.clone())));
    let admitted = join_all(calls)
        .await
        .iter()
        .filter(|decision| decision.is_admitted())
        .count();
    assert_eq!(
        admitted, BURST as usize,
        "admits exactly the burst under contention"
    );
}

/// State disappears once its arrival time passes, and the budget is full again.
pub async fn expires_state_after_its_arrival_time<R: RedisScriptRunner, A: RedisAdmin>(
    runner: R,
    admin: &A,
    namespace: &Namespace,
) {
    let service = RedisGlobalCheck::new(runner);
    let check = check("expiry", 1, Duration::from_millis(200), &unique_key());
    let key = check.key().to_redis_key(namespace);
    assert!(decide(&service, check.clone()).await.is_admitted());
    assert!(admin.get(&key).await.is_some());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(admin.get(&key).await, None, "state expires");
    assert!(decide(&service, check).await.is_admitted());
}

fn check(name: &str, max: u32, per: Duration, key: &str) -> LimitCheck {
    LimitCheck::new(
        Mode::Enforce,
        ScopedLimitName::new(format!("conformance/{name}")).expect("valid name"),
        None,
        RateConfig::new(max, per).expect("valid rate"),
        &ClientKey::new(key.to_string()).expect("valid key"),
    )
    .expect("valid check")
}

/// A client key no earlier run or other check has used.
fn unique_key() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_nanos();
    format!("{nanos}-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

async fn decide<R: RedisScriptRunner>(
    service: &RedisGlobalCheck<R>,
    check: LimitCheck,
) -> Decision {
    let results = service
        .clone()
        .oneshot(vec![check])
        .await
        .expect("valid batch");
    decision(&results[0])
}

fn decision(result: &Result<Decision, StoreError>) -> Decision {
    match result {
        Ok(decision) => *decision,
        Err(error) => panic!("the store did not answer: {error:?}"),
    }
}
