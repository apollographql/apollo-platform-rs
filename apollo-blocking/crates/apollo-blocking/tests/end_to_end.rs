//! End-to-end validation of `apollo-blocking` against the epic's success metrics.
//!
//! These tests exercise the public API (`BlockingServiceAdapter`, `ServiceBuilderExt`) through
//! realistic tower compositions to confirm the four scenarios called out in the review story:
//!
//! 1. The adapter future, when dropped mid-flight, cancels the child token so the blocking
//!    thread exits at its next polling point.
//! 2. A parent `CancellationToken` cancelled externally propagates into in-flight tasks.
//! 3. A panic inside the blocking task surfaces as `BlockingError::Panicked`, never as an
//!    unwinding panic in the async caller.
//! 4. Composing a concurrency-limit layer above the adapter back-pressures correctly — the
//!    adapter itself never refuses a request via `poll_ready`.

use std::convert::Infallible;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use apollo_blocking::{BlockingError, CancellationToken, ServiceBuilderExt};
use apollo_qos::concurrency_limit::ConcurrencyLimitLayer;
use futures::future::join_all;
use tower::{Service, ServiceBuilder, ServiceExt};

/// Scenario 1 — dropping the adapter future cancels the child token.
#[tokio::test]
async fn dropped_future_cancels_blocking_thread() {
    let started = Arc::new(AtomicUsize::new(0));
    let observed = Arc::new(AtomicUsize::new(0));

    let svc = {
        let started = Arc::clone(&started);
        let observed = Arc::clone(&observed);
        ServiceBuilder::new().blocking_service(
            "drop_test",
            None,
            move |_req: (), ct: CancellationToken| -> Result<(), Infallible> {
                started.fetch_add(1, Ordering::SeqCst);
                while !ct.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                observed.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        )
    };

    let mut svc = svc;
    let future = svc.call(());

    while started.load(Ordering::SeqCst) == 0 {
        tokio::task::yield_now().await;
    }

    drop(future);

    // Wait for the blocking thread to exit cooperatively.
    for _ in 0..1000 {
        if observed.load(Ordering::SeqCst) == 1 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("blocking thread did not observe cancellation after future drop");
}

/// Scenario 2 — a parent token cancellation flows into the child observed by blocking code.
#[tokio::test]
async fn parent_token_cancellation_propagates_to_in_flight_task() {
    let parent = CancellationToken::new();
    let observed = Arc::new(AtomicUsize::new(0));

    let svc = {
        let observed = Arc::clone(&observed);
        ServiceBuilder::new().blocking_service(
            "parent_token",
            Some(parent.clone()),
            move |_req: (), ct: CancellationToken| -> Result<(), Infallible> {
                while !ct.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                observed.fetch_add(1, Ordering::SeqCst);
                Ok(())
            },
        )
    };

    let task = tokio::spawn(svc.oneshot(()));

    tokio::time::sleep(Duration::from_millis(20)).await;
    parent.cancel();

    task.await.unwrap().unwrap();
    assert_eq!(observed.load(Ordering::SeqCst), 1);
}

/// Scenario 3 — a panic inside the blocking task surfaces as a typed error, not propagated.
#[tokio::test]
async fn panic_returns_well_typed_error() {
    let svc = ServiceBuilder::new().blocking_service(
        "panic_test",
        None,
        |_req: (), _ct: CancellationToken| -> Result<(), Infallible> {
            panic!("intentional panic for testing");
        },
    );

    let result = svc.oneshot(()).await;

    let err = result.expect_err("panic should yield Err, not propagate");
    assert!(matches!(err, BlockingError::Panicked));
    assert_eq!(err.to_string(), "blocking task panicked");
}

/// Scenario 4 — `apollo_qos::concurrency_limit::ConcurrencyLimitLayer::new(N)` above the
/// adapter caps the number of concurrent blocking tasks at N. The apollo-qos layer load-sheds
/// excess requests with a 503-style error rather than submitting them to the blocking pool, so
/// concurrent in-flight blocking work never exceeds the configured limit.
#[tokio::test]
async fn concurrency_limit_caps_in_flight_blocking_tasks() {
    const LIMIT: usize = 4;
    let in_flight = Arc::new(AtomicUsize::new(0));
    let max_observed = Arc::new(AtomicUsize::new(0));

    let svc = {
        let in_flight = Arc::clone(&in_flight);
        let max_observed = Arc::clone(&max_observed);
        ServiceBuilder::new()
            .layer(ConcurrencyLimitLayer::new(
                "concurrency_test",
                NonZeroUsize::new(LIMIT).unwrap(),
            ))
            .blocking_service(
                "concurrency_test",
                None,
                move |_req: (), _ct: CancellationToken| -> Result<(), Infallible> {
                    let now = in_flight.fetch_add(1, Ordering::SeqCst) + 1;
                    max_observed.fetch_max(now, Ordering::SeqCst);
                    // Hold the slot long enough for the limit to bind on overlapping callers.
                    std::thread::sleep(Duration::from_millis(50));
                    in_flight.fetch_sub(1, Ordering::SeqCst);
                    Ok(())
                },
            )
    };

    // Burst more requests than the limit can admit. apollo-qos load-sheds the excess.
    let total = LIMIT * 4;
    let calls: Vec<_> = (0..total).map(|_| svc.clone().oneshot(())).collect();
    let results = join_all(calls).await;

    let successes = results.iter().filter(|r| r.is_ok()).count();
    let max = max_observed.load(Ordering::SeqCst);

    assert!(
        max <= LIMIT,
        "expected concurrent blocking tasks to stay within {LIMIT}, observed {max}"
    );
    assert!(successes > 0, "no requests succeeded — test setup broken");
    assert!(
        successes < total,
        "no requests were load-shed — concurrency limit was not exercised"
    );
}

/// Adapter `poll_ready` itself never refuses — concurrency limiting is the outer layer's job.
#[tokio::test]
async fn adapter_poll_ready_is_always_ready() {
    let svc = ServiceBuilder::new().blocking_service(
        "ready_test",
        None,
        |_req: (), _ct: CancellationToken| -> Result<(), Infallible> { Ok(()) },
    );

    // `ready_oneshot` would loop forever if poll_ready returned Pending; reaching the call
    // below proves it returned Ready immediately.
    let _ = svc.oneshot(()).await;
}
