use std::fmt;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;
use std::task::Context;
use std::task::Poll;

use apollo_opentelemetry::metrics::RecordDurationGuard;
use apollo_opentelemetry::metrics::TrackGuard;
use sync_wrapper::SyncWrapper;
use tower::Service;

use crate::instruments::DropReason;
use crate::instruments::Instruments;

/// A cloneable handle to a pool of instances of a service, built by
/// [`PooledLayer`](crate::PooledLayer).
///
/// Cloning the handle never clones the service. Each [`poll_ready`](Service::poll_ready) takes
/// an idle instance, or clones a new one when none is idle, and polls it; the following
/// [`call`](Service::call) sends the request to that instance and returns it to the pool.
///
/// Dropping a handle after `poll_ready` and before `call` discards its instance, so any capacity
/// the instance reserved while becoming ready is released rather than kept by an idle instance.
/// An instance whose `poll_ready` fails is discarded too.
///
/// # Panics
///
/// [`call`](Service::call) panics unless [`poll_ready`](Service::poll_ready) has just returned
/// `Poll::Ready(Ok(()))` on the same handle.
pub struct Pooled<S> {
    pool: Arc<Pool<S>>,
    lent: SyncWrapper<Option<Lent<S>>>,
}

/// An instance of the service, counted in its current state until it is dropped.
struct Counted<S> {
    service: S,
    count: TrackGuard<i64>,
}

/// An instance taken from the pool by a handle, until the handle calls it.
struct Lent<S> {
    copy: Counted<S>,
    ready_timer: Option<RecordDurationGuard>,
}

struct Pool<S> {
    name: &'static str,
    max_idle: usize,
    /// Locked only to clone a new instance, so taking and returning idle instances never waits
    /// on a clone. `S` need not be `Sync`, so even cloning through `&S` needs the lock.
    prototype: Mutex<S>,
    idle: Mutex<Vec<Counted<S>>>,
    instruments: Instruments,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // The pool's state is a list of whole instances, so a panic elsewhere cannot leave it torn.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<S: Clone> Pool<S> {
    fn lend(&self) -> Lent<S> {
        let idle = lock(&self.idle).pop();
        let copy = match idle {
            Some(mut copy) => {
                self.instruments.set_in_use(&mut copy.count);
                copy
            }
            None => {
                let _timer = self.instruments.time_create();
                Counted {
                    service: lock(&self.prototype).clone(),
                    count: self.instruments.track_instance(),
                }
            }
        };
        Lent {
            copy,
            ready_timer: Some(self.instruments.time_ready()),
        }
    }

    fn put_back(&self, mut copy: Counted<S>) {
        // Counted as idle before taking the lock to keep metrics out of it; an instance dropped
        // because the pool is full then leaves the idle count it briefly joined.
        self.instruments.set_idle(&mut copy.count);
        let mut idle = lock(&self.idle);
        if idle.len() < self.max_idle {
            idle.push(copy);
        } else {
            // Dropping an instance can be expensive, so do it after releasing the lock.
            drop(idle);
            drop(copy);
            self.instruments.dropped(DropReason::Full);
        }
    }
}

impl<S> Pooled<S> {
    pub(crate) fn new(name: &'static str, max_idle: usize, service: S) -> Self {
        Self {
            pool: Arc::new(Pool {
                name,
                max_idle,
                prototype: Mutex::new(service),
                idle: Mutex::new(Vec::new()),
                instruments: Instruments::new(name),
            }),
            lent: SyncWrapper::new(None),
        }
    }
}

impl<S> Clone for Pooled<S> {
    fn clone(&self) -> Self {
        Self {
            pool: Arc::clone(&self.pool),
            lent: SyncWrapper::new(None),
        }
    }
}

impl<S> Drop for Pooled<S> {
    fn drop(&mut self) {
        if let Some(lent) = self.lent.get_mut().take() {
            drop(lent);
            self.pool.instruments.dropped(DropReason::Abandoned);
        }
    }
}

impl<S> fmt::Debug for Pooled<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pooled")
            .field("name", &self.pool.name)
            .field("max_idle", &self.pool.max_idle)
            .finish_non_exhaustive()
    }
}

impl<S, Request> Service<Request> for Pooled<S>
where
    S: Service<Request> + Clone,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        let slot = self.lent.get_mut();
        let lent = slot.get_or_insert_with(|| self.pool.lend());
        let poll = lent.copy.service.poll_ready(cx);
        match poll {
            Poll::Ready(Ok(())) => drop(lent.ready_timer.take()),
            Poll::Ready(Err(_)) => {
                // A service that failed readiness may not be usable again.
                *slot = None;
                self.pool.instruments.dropped(DropReason::Failed);
            }
            Poll::Pending => {}
        }
        poll
    }

    fn call(&mut self, request: Request) -> Self::Future {
        let Lent { mut copy, .. } = self
            .lent
            .get_mut()
            .take()
            .expect("poll_ready must return Ready(Ok(())) before call");
        let future = copy.service.call(request);
        self.pool.put_back(copy);
        future
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;
    use std::sync::atomic::Ordering;

    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metric;
    use tower_test::assert_request_eq;
    use tower_test::mock::Handle;
    use tower_test::mock::Mock;
    use tower_test::mock::Spawn;

    use super::*;

    struct CountsClones<S> {
        inner: S,
        clones: Arc<AtomicUsize>,
    }

    impl<S: Clone> Clone for CountsClones<S> {
        fn clone(&self) -> Self {
            self.clones.fetch_add(1, Ordering::Relaxed);
            Self {
                inner: self.inner.clone(),
                clones: Arc::clone(&self.clones),
            }
        }
    }

    impl<S: Service<Request>, Request> Service<Request> for CountsClones<S> {
        type Response = S::Response;
        type Error = S::Error;
        type Future = S::Future;

        fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), S::Error>> {
            self.inner.poll_ready(cx)
        }

        fn call(&mut self, request: Request) -> Self::Future {
            self.inner.call(request)
        }
    }

    type Pool = Spawn<Pooled<CountsClones<Mock<(), ()>>>>;

    fn pool(max_idle: usize) -> (Pool, Handle<(), ()>) {
        tower_test::mock::spawn_with(|mock| {
            Pooled::new(
                "test",
                max_idle,
                CountsClones {
                    inner: mock,
                    clones: Arc::default(),
                },
            )
        })
    }

    fn clones(pool: &Pool) -> usize {
        lock(&pool.get_ref().pool.prototype)
            .clones
            .load(Ordering::Relaxed)
    }

    fn idle_copies(pool: &Pool) -> usize {
        lock(&pool.get_ref().pool.idle).len()
    }

    fn assert_ready(pool: &mut Pool) {
        let poll = pool.poll_ready();
        assert!(matches!(poll, Poll::Ready(Ok(()))), "{poll:?}");
    }

    /// Sends one request through a pool that is already ready and answers it.
    async fn call(pool: &mut Pool, handle: &mut Handle<(), ()>) {
        let response = pool.call(());
        assert_request_eq!(handle, ()).send_response(());
        response.await.unwrap();
    }

    #[test]
    fn pooled_is_send_and_sync_when_the_service_is_send() {
        fn assert_send_sync<T: Send + Sync>() {}
        // `Cell` is `Send` but not `Sync`.
        assert_send_sync::<Pooled<std::cell::Cell<u8>>>();
    }

    #[test]
    fn cloning_the_handle_does_not_clone_the_service() {
        let (pool, _handle) = pool(8);

        let handles: Vec<_> = (0..10).map(|_| pool.clone()).collect();

        assert_eq!(handles.len(), 10);
        assert_eq!(clones(&pool), 0);
    }

    #[tokio::test]
    async fn sequential_calls_reuse_one_copy() {
        let (mut pool, mut handle) = pool(8);

        for _ in 0..10 {
            assert_ready(&mut pool);
            call(&mut pool, &mut handle).await;
        }

        assert_eq!(clones(&pool), 1);
    }

    #[tokio::test]
    async fn readiness_comes_from_the_inner_service() {
        let (mut pool, mut handle) = pool(8);

        handle.allow(0);
        assert!(pool.poll_ready().is_pending());

        handle.allow(1);
        assert!(pool.is_woken());
        assert_ready(&mut pool);
        call(&mut pool, &mut handle).await;
    }

    #[tokio::test]
    async fn idle_copies_beyond_the_cap_are_dropped() {
        let (pool, mut handle) = pool(2);
        let mut handles: Vec<_> = (0..5).map(|_| pool.clone()).collect();

        for pooled in &mut handles {
            assert_ready(pooled);
        }
        for pooled in &mut handles {
            call(pooled, &mut handle).await;
        }

        assert_eq!(clones(&pool), 5);
        assert_eq!(idle_copies(&pool), 2);
    }

    #[tokio::test]
    async fn a_cap_of_zero_clones_for_every_request() {
        let (mut pool, mut handle) = pool(0);

        for _ in 0..3 {
            assert_ready(&mut pool);
            call(&mut pool, &mut handle).await;
        }

        assert_eq!(clones(&pool), 3);
        assert_eq!(idle_copies(&pool), 0);
    }

    #[tokio::test]
    async fn a_copy_dropped_before_call_is_not_reused() {
        let (mut pool, mut handle) = pool(8);

        let mut abandoned = pool.clone();
        assert_ready(&mut abandoned);
        drop(abandoned);
        assert_ready(&mut pool);
        call(&mut pool, &mut handle).await;

        assert_eq!(clones(&pool), 2);
    }

    #[tokio::test]
    async fn a_waiting_handle_keeps_its_copy() {
        let (mut waiting, mut handle) = pool(8);
        let mut other = waiting.clone();

        handle.allow(0);
        assert!(waiting.poll_ready().is_pending());
        handle.allow(1);
        assert_ready(&mut other);
        call(&mut other, &mut handle).await;

        handle.allow(1);
        assert_ready(&mut waiting);
        assert_eq!(clones(&waiting), 2);
        assert_eq!(idle_copies(&waiting), 1);
    }

    #[tokio::test]
    async fn a_copy_that_fails_readiness_is_not_reused() {
        let (mut pool, mut handle) = pool(8);

        handle.send_error("not ready");
        assert!(matches!(pool.poll_ready(), Poll::Ready(Err(_))));

        assert_ready(&mut pool);
        assert_eq!(clones(&pool), 2);
        assert_eq!(idle_copies(&pool), 0);
    }

    #[tokio::test]
    async fn copies_are_reported_as_idle_or_in_use() {
        let ctx = TelemetryContext::new();
        let (mut pool, mut handle) = pool(8);

        assert_ready(&mut pool);
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 1, "apollo.service_pool.name" = "test", "apollo.service_pool.instance.state" = "in_use");
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 0, "apollo.service_pool.instance.state" = "idle");

        call(&mut pool, &mut handle).await;
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 0, "apollo.service_pool.instance.state" = "in_use");
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 1, "apollo.service_pool.instance.state" = "idle");

        drop(pool);
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 0, "apollo.service_pool.instance.state" = "idle");
    }

    #[tokio::test]
    async fn acquire_time_is_recorded_by_phase() {
        let ctx = TelemetryContext::new();
        let (mut pool, mut handle) = pool(8);

        for _ in 0..3 {
            assert_ready(&mut pool);
            call(&mut pool, &mut handle).await;
        }

        // One instance was made; every request waited for its instance to become ready.
        assert_metric!(ctx, "apollo.service_pool.acquire.duration", count: 1, "apollo.service_pool.name" = "test", "apollo.service_pool.acquire.phase" = "create");
        assert_metric!(ctx, "apollo.service_pool.acquire.duration", count: 3, "apollo.service_pool.acquire.phase" = "ready");
    }

    #[tokio::test]
    async fn readiness_is_timed_once_per_request() {
        let ctx = TelemetryContext::new();
        let (mut pool, _handle) = pool(8);

        assert_ready(&mut pool);
        assert_ready(&mut pool);

        assert_metric!(ctx, "apollo.service_pool.acquire.duration", count: 1, "apollo.service_pool.acquire.phase" = "ready");
    }

    #[tokio::test]
    async fn a_wait_cancelled_before_the_copy_is_ready_is_recorded() {
        let ctx = TelemetryContext::new();
        let (mut pool, mut handle) = pool(8);

        handle.allow(0);
        assert!(pool.poll_ready().is_pending());
        drop(pool);

        assert_metric!(ctx, "apollo.service_pool.acquire.duration", count: 1, "apollo.service_pool.acquire.phase" = "ready");
    }

    #[tokio::test]
    async fn dropped_copies_are_counted_by_reason() {
        let ctx = TelemetryContext::new();
        let (pool, mut handle) = pool(0);

        let mut full = pool.clone();
        assert_ready(&mut full);
        call(&mut full, &mut handle).await;

        let mut abandoned = pool.clone();
        assert_ready(&mut abandoned);
        drop(abandoned);

        handle.send_error("not ready");
        assert!(matches!(pool.clone().poll_ready(), Poll::Ready(Err(_))));

        for reason in ["full", "abandoned", "failed"] {
            assert_metric!(ctx, "apollo.service_pool.instance.dropped", value: 1, "apollo.service_pool.name" = "test", "apollo.service_pool.instance.drop_reason" = reason);
        }
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 0, "apollo.service_pool.instance.state" = "in_use");
    }

    #[tokio::test]
    async fn copies_dropped_as_full_leave_the_idle_count() {
        let ctx = TelemetryContext::new();
        let (pool, mut handle) = pool(1);
        let mut handles: Vec<_> = (0..3).map(|_| pool.clone()).collect();

        for pooled in &mut handles {
            assert_ready(pooled);
        }
        for pooled in &mut handles {
            call(pooled, &mut handle).await;
        }

        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 1, "apollo.service_pool.instance.state" = "idle");
        assert_metric!(ctx, "apollo.service_pool.instance.count", value: 0, "apollo.service_pool.instance.state" = "in_use");
        assert_metric!(ctx, "apollo.service_pool.instance.dropped", value: 2, "apollo.service_pool.instance.drop_reason" = "full");
    }

    #[test]
    #[should_panic(expected = "poll_ready must return Ready(Ok(())) before call")]
    fn call_without_poll_ready_panics() {
        let (mut pool, _handle) = pool(8);

        drop(pool.call(()));
    }
}
