use std::time::Duration;

use log::error;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Gauge;
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

/// Passed to the callback in [`GaugeExt::poll`](super::ext::GaugeExt::poll), mirroring the
/// [`ObservableGauge`](opentelemetry::metrics::ObservableGauge) callback API.
pub struct GaugeObserver<'a, T>(&'a Gauge<T>);

impl<T> GaugeObserver<'_, T> {
    /// Records one value for the gauge with the given attributes.
    ///
    /// Call this more than once per tick to report several attribute
    /// combinations (for example, one value per cache backend) from a single callback.
    pub fn observe(&self, value: T, attributes: &[KeyValue]) {
        self.0.record(value, attributes);
    }
}

/// Cancels the background task spawned by [`GaugeExt::poll`](super::ext::GaugeExt::poll) on drop.
///
/// Dropping this guard aborts the task but does not wait for it to actually
/// exit: a callback invocation already in progress still runs to completion
/// first. Use [`shutdown`](Self::shutdown) when the caller must be certain no
/// further callback invocations will occur — for example, before tearing
/// down state the callback reads from.
#[must_use]
pub struct PollGuard {
    handle: JoinHandle<()>,
}

impl PollGuard {
    /// Spawns a background task that calls `callback` with a [`GaugeObserver`] for
    /// `gauge` every `interval`. The first tick fires immediately.
    #[track_caller]
    pub fn new<T: Send + 'static>(
        gauge: Gauge<T>,
        interval: Duration,
        callback: impl Fn(&GaugeObserver<T>) + Send + 'static,
    ) -> Self
    where
        Gauge<T>: Send + 'static,
    {
        // Identifies the call site in the log line emitted if `callback` panics, since
        // `Gauge<T>` has no way to report its own name back.
        let location = std::panic::Location::caller();

        let handle = tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            // Keep ticks aligned to the original fixed schedule rather than rebasing
            // after a delay (`Delay`) or bursting to catch up (`Burst`, the default).
            // A delayed tick is simply skipped, so on a graph of sampled values a slow
            // callback shows up as a clean gap on an otherwise regular grid, rather
            // than every later sample silently drifting later too.
            ticker.set_missed_tick_behavior(MissedTickBehavior::Skip);

            loop {
                ticker.tick().await;
                let observer = GaugeObserver(&gauge);
                // The callback is caller-provided and runs on every tick for the
                // life of the process; a panic here must not silently end metric
                // collection permanently. Catch it, log it, and keep polling.
                if let Err(payload) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(&observer)))
                {
                    let message = payload
                        .downcast_ref::<&str>()
                        .copied()
                        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
                        .unwrap_or("unknown panic payload");
                    error!("gauge poll callback panicked ({location}): {message}");
                }
            }
        });

        Self { handle }
    }

    /// Aborts the background task and waits for it to exit.
    ///
    /// Unlike dropping the guard, this guarantees no further callback
    /// invocations happen once it returns: this waits for any callback
    /// invocation already in progress to finish before the task exits,
    /// rather than just signaling it to do so.
    pub async fn shutdown(mut self) {
        self.handle.abort();
        let _ = (&mut self.handle).await;
    }
}

impl Drop for PollGuard {
    fn drop(&mut self) {
        // `abort()` requests cancellation at the task's next `.await` point (i.e.
        // between ticks); it does not itself block, matching this guard's
        // documented "does not wait" drop behavior.
        self.handle.abort();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use apollo_opentelemetry_test::TelemetryContext;
    use opentelemetry::global;
    use opentelemetry::metrics::Gauge;

    use crate::metrics::GaugeExt;

    use super::{GaugeObserver, PollGuard};

    /// Calls `gauge.poll(...)` and reports the call site via the same
    /// `#[track_caller]` propagation `PollGuard` itself uses, so the two always
    /// agree regardless of how the surrounding test code gets reformatted.
    #[track_caller]
    fn poll_at_call_site<T: Send + 'static>(
        gauge: &Gauge<T>,
        interval: Duration,
        callback: impl Fn(&GaugeObserver<T>) + Send + 'static,
    ) -> (PollGuard, String)
    where
        Gauge<T>: Clone + Send + 'static,
    {
        let call_site = std::panic::Location::caller().to_string();
        (gauge.poll(interval, callback), call_site)
    }

    #[tokio::test]
    async fn callback_fires_at_interval() {
        let ctx = TelemetryContext::new();
        let gauge = global::meter_provider()
            .meter("test")
            .i64_gauge("test.polled")
            .build();

        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_clone = ticks.clone();
        let guard = gauge.poll(Duration::from_millis(10), move |observer| {
            ticks_clone.fetch_add(1, Ordering::SeqCst);
            observer.observe(1, &[]);
        });

        // Real short interval + a bounded wait, following the pattern
        // `TelemetryContext::wait_for_metric` establishes for background-task metrics
        // rather than a paused clock, since the poll task genuinely needs to run.
        ctx.wait_for_metric("test.polled", Duration::from_secs(5))
            .await;
        tokio::time::sleep(Duration::from_millis(50)).await;

        assert!(
            ticks.load(Ordering::SeqCst) >= 2,
            "expected multiple ticks, got {}",
            ticks.load(Ordering::SeqCst)
        );

        guard.shutdown().await;
    }

    #[tokio::test]
    async fn shutdown_stops_further_ticks() {
        let ctx = TelemetryContext::new();
        let gauge = global::meter_provider()
            .meter("test")
            .i64_gauge("test.polled")
            .build();

        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_clone = ticks.clone();
        let guard = gauge.poll(Duration::from_millis(10), move |observer| {
            ticks_clone.fetch_add(1, Ordering::SeqCst);
            observer.observe(1, &[]);
        });

        ctx.wait_for_metric("test.polled", Duration::from_secs(5))
            .await;
        guard.shutdown().await;

        let count_at_shutdown = ticks.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;

        assert_eq!(
            ticks.load(Ordering::SeqCst),
            count_at_shutdown,
            "no more ticks should fire once shutdown() has returned"
        );
    }

    #[tokio::test]
    async fn drop_cancels_the_task() {
        let ctx = TelemetryContext::new();
        let gauge = global::meter_provider()
            .meter("test")
            .i64_gauge("test.polled")
            .build();

        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_clone = ticks.clone();
        let guard = gauge.poll(Duration::from_millis(10), move |observer| {
            ticks_clone.fetch_add(1, Ordering::SeqCst);
            observer.observe(1, &[]);
        });

        ctx.wait_for_metric("test.polled", Duration::from_secs(5))
            .await;
        drop(guard); // no `shutdown()` — exercise the plain-drop path

        // `#[tokio::test]` uses a single-threaded runtime, so this test body and the
        // poll task only ever interleave at await points. `abort()` reschedules the
        // task to be dropped on its next poll rather than waiting for its timer to
        // fire, so yielding a few times is enough to guarantee the task has actually
        // exited before we snapshot the tick count below.
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        let count_after_drop = ticks.load(Ordering::SeqCst);

        // Yield a few more times so the task would get a chance to run (and tick
        // again) here too, if `abort()` had somehow failed to stop it.
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }

        assert_eq!(
            ticks.load(Ordering::SeqCst),
            count_after_drop,
            "dropping the guard should stop the task promptly"
        );
    }

    #[tokio::test]
    async fn multiple_observe_calls_per_tick_all_record() {
        let ctx = TelemetryContext::new();
        let gauge = global::meter_provider()
            .meter("test")
            .i64_gauge("test.multi")
            .build();

        let guard = gauge.poll(Duration::from_millis(10), move |observer| {
            observer.observe(1, &[opentelemetry::KeyValue::new("kind", "memory")]);
            observer.observe(2, &[opentelemetry::KeyValue::new("kind", "redis")]);
        });

        ctx.wait_for_metric("test.multi", Duration::from_secs(5))
            .await;
        guard.shutdown().await;

        apollo_opentelemetry_test::assert_metric!(ctx, "test.multi", value: 1, "kind" = "memory");
        apollo_opentelemetry_test::assert_metric!(ctx, "test.multi", value: 2, "kind" = "redis");
    }

    #[tokio::test]
    async fn callback_panic_does_not_kill_the_task() {
        let ctx = TelemetryContext::new();
        let gauge = global::meter_provider()
            .meter("test")
            .i64_gauge("test.polled")
            .build();

        let ticks = Arc::new(AtomicUsize::new(0));
        let ticks_clone = ticks.clone();
        let callback = move |observer: &GaugeObserver<i64>| {
            let n = ticks_clone.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                panic!("boom");
            }
            observer.observe(1, &[]);
        };
        let (guard, call_site) = poll_at_call_site(&gauge, Duration::from_millis(10), callback);

        // The first tick panics; wait for a later, successful tick to prove the
        // task survived rather than dying silently with the panicking task.
        ctx.wait_for_metric("test.polled", Duration::from_secs(5))
            .await;
        guard.shutdown().await;

        assert!(
            ticks.load(Ordering::SeqCst) >= 2,
            "expected ticking to continue after the callback panicked"
        );
        apollo_opentelemetry_test::assert_log_contains!(ctx, &call_site, level = log::Level::Error);
        apollo_opentelemetry_test::assert_log_contains!(ctx, "boom", level = log::Level::Error);
    }
}
