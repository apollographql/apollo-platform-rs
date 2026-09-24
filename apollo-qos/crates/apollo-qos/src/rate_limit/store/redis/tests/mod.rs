use super::*;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::gcra::vectors::VECTORS;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::ScopedLimitName;
use lua_runner::LuaRunner;
use lua_runner::Stored;
use std::error::Error as _;
use tower::ServiceExt as _;

mod lua_runner;

fn text(value: &str) -> Stored {
    Stored::Text(value.to_string())
}

fn rate(max: u32, per: Duration) -> RateConfig {
    RateConfig::new(max, per).unwrap()
}

fn namespace() -> Namespace {
    Namespace::new("test").unwrap()
}

fn redis_key(check: &LimitCheck) -> String {
    check.key().to_redis_key(&namespace())
}

fn check_service(runner: LuaRunner) -> RedisGlobalCheck<LuaRunner> {
    RedisGlobalCheck::new(runner, namespace())
}

fn check(mode: Mode, name: &str, rate: &RateConfig, client: &str) -> LimitCheck {
    LimitCheck::new(
        mode,
        ScopedLimitName::new(name).unwrap(),
        None,
        rate.clone(),
        &ClientKey::new(client.to_string()).unwrap(),
    )
    .unwrap()
}

async fn run(
    service: &RedisGlobalCheck<LuaRunner>,
    checks: Vec<LimitCheck>,
) -> Vec<Result<Decision, StoreError>> {
    service.clone().oneshot(checks).await.expect("valid batch")
}

fn decision(result: &Result<Decision, StoreError>) -> Decision {
    *result.as_ref().expect("the store answered")
}

#[tokio::test]
async fn script_matches_the_shared_vectors() {
    for vector in VECTORS {
        let runner = LuaRunner::new(false);
        let store = runner.store_handle();
        let service = check_service(runner);
        let check = check(Mode::Enforce, "limit", &vector.rate(), "client");
        for (index, step) in vector.steps.iter().enumerate() {
            store.set_now_us(step.now_us);
            let results = run(&service, vec![check.clone()]).await;
            assert_eq!(
                step.expected(),
                decision(&results[0]),
                "{} step {index} at {}µs",
                vector.name,
                step.now_us
            );
        }
    }
}

#[tokio::test]
async fn equivalent_durations_use_the_same_key_and_decisions() {
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let seconds = check(
        Mode::Enforce,
        "limit",
        &rate(3, Duration::from_secs(1)),
        "client",
    );
    let millis = check(
        Mode::Enforce,
        "limit",
        &rate(3, Duration::from_millis(1000)),
        "client",
    );
    assert_eq!(redis_key(&seconds), redis_key(&millis));

    let service = check_service(runner);
    store.set_now_us(0);
    let first = run(&service, vec![seconds]).await;
    let second = run(&service, vec![millis]).await;
    // Both spend the same budget.
    assert_eq!(decision(&first[0]).quota().remaining, 2);
    assert_eq!(decision(&second[0]).quota().remaining, 1);
}

#[tokio::test]
async fn admission_expires_state_at_the_theoretical_arrival_time() {
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let check = check(
        Mode::Enforce,
        "limit",
        &rate(3, Duration::from_secs(1)),
        "client",
    );
    let key = redis_key(&check);
    let service = check_service(runner);

    store.set_now_us(0);
    run(&service, vec![check.clone()]).await;
    // TAT is 333333⅓µs, so the state expires at 334ms.
    assert_eq!(store.get(&key), Some(text("1:333333:1")));
    assert_eq!(store.expiry_ms(&key), Some(334));
}

#[tokio::test]
async fn enforced_and_observed_budgets_are_separate() {
    let one_per_hour = rate(1, Duration::from_secs(3600));
    let service = check_service(LuaRunner::new(false));
    let enforced = check(Mode::Enforce, "limit", &one_per_hour, "client");
    let observed = check(Mode::Observe, "limit", &one_per_hour, "client");

    let results = run(&service, vec![enforced.clone()]).await;
    assert!(decision(&results[0]).is_admitted());
    let results = run(&service, vec![enforced, observed]).await;
    assert!(!decision(&results[0]).is_admitted());
    assert!(decision(&results[1]).is_admitted());
}

#[tokio::test]
async fn a_single_server_runs_every_check_in_one_call_in_request_order() {
    let runner = LuaRunner::new(false);
    let a = check(
        Mode::Enforce,
        "a",
        &rate(5, Duration::from_secs(1)),
        "alice",
    );
    let b = check(Mode::Enforce, "b", &rate(9, Duration::from_secs(1)), "bob");
    let expected_keys = vec![redis_key(&a), redis_key(&b)];
    let service = check_service(runner);

    let results = run(&service, vec![a, b]).await;
    assert_eq!(decision(&results[0]).quota().remaining, 4);
    assert_eq!(decision(&results[1]).quota().remaining, 8);
    assert_eq!(service.runner.calls(), vec![expected_keys]);
}

#[tokio::test]
async fn cluster_groups_by_slot_and_keeps_request_order() {
    let runner = LuaRunner::new(true);
    let per_second = |max| rate(max, Duration::from_secs(1));
    // Same client key: one slot, despite different names and rates.
    let alice_a = check(Mode::Enforce, "a", &per_second(5), "alice");
    let alice_b = check(Mode::Enforce, "b", &per_second(7), "alice");
    let bob = check(Mode::Enforce, "a", &per_second(9), "bob");
    assert_eq!(alice_a.key().slot(), alice_b.key().slot());
    assert_ne!(alice_a.key().slot(), bob.key().slot());
    let service = check_service(runner);

    let results = run(&service, vec![alice_a, bob, alice_b]).await;
    let remaining: Vec<u64> = results
        .iter()
        .map(|r| decision(r).quota().remaining)
        .collect();
    assert_eq!(remaining, vec![4, 8, 6]);

    let calls = service.runner.calls();
    assert_eq!(calls.len(), 2);
    let sizes: HashSet<usize> = calls.iter().map(Vec::len).collect();
    assert_eq!(sizes, HashSet::from([1, 2]));
}

#[tokio::test]
async fn distinct_identities_in_one_slot_share_a_call_but_not_a_budget() {
    let one_per_hour = rate(1, Duration::from_secs(3600));
    let first = check(Mode::Enforce, "limit", &one_per_hour, "k0");
    let colliding = (1..)
        .map(|index| check(Mode::Enforce, "limit", &one_per_hour, &format!("k{index}")))
        .find(|candidate| candidate.key().slot() == first.key().slot())
        .expect("another key maps to the same slot");
    let service = check_service(LuaRunner::new(true));

    let results = run(&service, vec![first, colliding]).await;
    assert!(results.iter().all(|result| decision(result).is_admitted()));
    assert_eq!(service.runner.calls().len(), 1);
}

#[tokio::test]
async fn a_failed_slot_group_fails_only_its_own_checks() {
    let per_second = rate(5, Duration::from_secs(1));
    let alice = check(Mode::Enforce, "limit", &per_second, "alice");
    let bob = check(Mode::Enforce, "limit", &per_second, "bob");
    let service = check_service(LuaRunner::new(true).failing_key(redis_key(&alice)));

    let results = run(&service, vec![alice, bob]).await;
    let Err(StoreError::Request(cause)) = &results[0] else {
        panic!("alice's group failed");
    };
    assert_eq!(cause.to_string(), "connection dropped");
    assert!(results[0].as_ref().unwrap_err().source().is_some());
    assert!(decision(&results[1]).is_admitted());
}

#[tokio::test]
async fn malformed_state_fails_its_entry_and_is_left_unchanged() {
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let per_second = rate(5, Duration::from_secs(1));
    let broken = check(Mode::Enforce, "limit", &per_second, "alice");
    let healthy = check(Mode::Enforce, "limit", &per_second, "bob");
    let broken_key = redis_key(&broken);
    let service = check_service(runner);

    for value in ["garbage", "1:01:0", "1:10:5", "2:10:0"] {
        store.set(&broken_key, text(value));
        let results = run(&service, vec![broken.clone(), healthy.clone()]).await;
        assert!(
            matches!(
                results[0],
                Err(StoreError::Protocol(ProtocolError::StoredState))
            ),
            "{value}"
        );
        assert!(decision(&results[1]).is_admitted());
        assert_eq!(store.get(&broken_key), Some(text(value)));
    }
}

#[tokio::test]
async fn a_key_holding_another_type_fails_only_its_own_check() {
    // Redis raises WRONGTYPE when GET reads a hash. The earlier check has already written its
    // state, so the script must answer both checks rather than abort.
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let per_second = rate(5, Duration::from_secs(1));
    let healthy = check(Mode::Enforce, "limit", &per_second, "alice");
    let hash = check(Mode::Enforce, "limit", &per_second, "bob");
    store.set(&redis_key(&hash), Stored::Hash);
    let service = check_service(runner);

    let results = run(&service, vec![healthy.clone(), hash.clone()]).await;
    assert_eq!(decision(&results[0]).quota().remaining, 4);
    assert!(matches!(
        results[1],
        Err(StoreError::Protocol(ProtocolError::StoredState))
    ));
    assert!(store.get(&redis_key(&healthy)).is_some());
    assert_eq!(store.get(&redis_key(&hash)), Some(Stored::Hash));
}

#[tokio::test]
async fn state_further_ahead_than_a_full_refill_is_an_error() {
    // A backward clock jump leaves the stored arrival time too far in the future.
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let check = check(
        Mode::Enforce,
        "limit",
        &rate(3, Duration::from_secs(1)),
        "client",
    );
    store.set(&redis_key(&check), text("1:1000001:0"));
    let service = check_service(runner);

    store.set_now_us(0);
    let results = run(&service, vec![check]).await;
    assert!(matches!(
        results[0],
        Err(StoreError::Protocol(ProtocolError::StoredState))
    ));
}

#[tokio::test]
async fn invalid_batches_fail_before_contacting_redis() {
    let per_second = rate(1, Duration::from_secs(1));
    let service = check_service(LuaRunner::new(false));

    let too_many = (0..=MAX_CHECKS)
        .map(|index| check(Mode::Enforce, "limit", &per_second, &index.to_string()))
        .collect();
    let error = service.clone().oneshot(too_many).await.unwrap_err();
    assert_eq!(error.downcast_ref(), Some(&BatchError::TooManyChecks));

    let same = check(Mode::Enforce, "limit", &per_second, "client");
    let error = service
        .clone()
        .oneshot(vec![same.clone(), same])
        .await
        .unwrap_err();
    assert_eq!(error.downcast_ref(), Some(&BatchError::DuplicateBudget));

    assert!(run(&service, Vec::new()).await.is_empty());
    assert!(service.runner.calls().is_empty());
}

#[tokio::test]
async fn the_script_rejects_invalid_calls_without_writing() {
    let runner = LuaRunner::new(false);
    let store = runner.store_handle();
    let check = check(
        Mode::Enforce,
        "limit",
        &rate(3, Duration::from_secs(1)),
        "client",
    );
    let key = redis_key(&check);
    let arg = |text: &'static str| Bytes::from_static(text.as_bytes());

    let invalid = [
        vec![arg("2"), arg("3"), arg("1000000")],
        vec![arg("1"), arg("3")],
        vec![arg("1"), arg("03"), arg("1000000")],
        vec![arg("1"), arg("0"), arg("1000000")],
        vec![arg("1"), arg("1000000"), arg("86400000000")],
    ];
    for args in invalid {
        let result = runner.run(vec![key.clone()], args).await;
        assert!(result.is_err());
    }
    let duplicate = runner
        .run(
            vec![key.clone(), key.clone()],
            script_args([&check, &check].into_iter()),
        )
        .await;
    assert!(duplicate.is_err());
    assert_eq!(store.get(&key), None);
}

mod decoding {
    use super::*;

    fn bulk(text: &str) -> ScriptReply {
        ScriptReply::Bulk(Bytes::copy_from_slice(text.as_bytes()))
    }

    fn entry(fields: &[&str]) -> ScriptReply {
        ScriptReply::Array(fields.iter().map(|field| bulk(field)).collect())
    }

    fn decode(entry: ScriptReply) -> Result<Decision, StoreError> {
        decode_entry(entry, &rate(3, Duration::from_secs(1)))
    }

    fn protocol(result: Result<Decision, StoreError>) -> ProtocolError {
        match result {
            Err(StoreError::Protocol(error)) => error,
            other => panic!("expected a protocol error, got {other:?}"),
        }
    }

    #[test]
    fn decodes_admissions_and_rejections() {
        assert_eq!(
            decode(entry(&["ok", "1", "2", "333334", "0"])).unwrap(),
            Decision::Admitted {
                quota: QuotaSnapshot {
                    remaining: 2,
                    reset_after: Duration::from_micros(333_334),
                }
            }
        );
        assert_eq!(
            decode(entry(&["ok", "0", "0", "1000000", "333334"])).unwrap(),
            Decision::Rejected {
                quota: QuotaSnapshot {
                    remaining: 0,
                    reset_after: Duration::from_secs(1),
                },
                retry_after: Duration::from_micros(333_334),
            }
        );
    }

    #[test]
    fn rejects_inconsistent_or_non_canonical_values() {
        let invalid = [
            &["ok", "1", "02", "333334", "0"][..],
            &["ok", "1", "2", "333334", "5"],
            &["ok", "1", "2", "0", "0"],
            &["ok", "0", "1", "1000000", "5"],
            &["ok", "0", "0", "1000000", "0"],
            &["ok", "2", "0", "1000000", "5"],
            &["ok", "1", "-1", "333334", "0"],
            &["ok", "1", "1e3", "333334", "0"],
            &["ok", "1", "3", "333334", "0"],
            &["ok", "1", "4", "333334", "0"],
            &["ok", "1", "2", "1000001", "0"],
            &["ok", "0", "0", "1000000", "1000001"],
            &["ok", "1", "99999999999999999", "333334", "0"],
        ];
        for fields in invalid {
            assert_eq!(
                protocol(decode(entry(fields))),
                ProtocolError::InvalidValue,
                "{fields:?}"
            );
        }
    }

    #[test]
    fn rejects_unknown_entries() {
        let unknown = [
            entry(&["ok", "1", "2", "333334"]),
            entry(&["maybe", "1", "2", "333334", "0"]),
            entry(&["error", "busy"]),
            ScriptReply::Other,
            bulk("ok"),
            ScriptReply::Array(vec![bulk("ok"), ScriptReply::Other]),
        ];
        for entry in unknown {
            assert_eq!(
                protocol(decode(entry.clone())),
                ProtocolError::UnknownEntry,
                "{entry:?}"
            );
        }
        assert_eq!(
            protocol(decode(entry(&["error", "protocol"]))),
            ProtocolError::StoredState
        );
    }

    #[test]
    fn a_malformed_reply_fails_the_whole_group() {
        let per_second = rate(3, Duration::from_secs(1));
        let rates = [&per_second, &per_second];
        for reply in [
            ScriptReply::Other,
            ScriptReply::Array(vec![entry(&["ok", "1", "2", "333334", "0"])]),
        ] {
            let results = decode_group(Ok(reply), rates.into_iter());
            assert_eq!(results.len(), 2);
            for result in results {
                assert_eq!(protocol(result), ProtocolError::ReplyShape);
            }
        }
    }
}
