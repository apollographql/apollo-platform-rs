use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll, ready};

use pin_project_lite::pin_project;
use tokio::task::JoinHandle;
use tokio_util::sync::{CancellationToken, DropGuard};
use tower::Service;

use crate::error::BlockingError;
use crate::service::BlockingService;

/// Tower [`Service`] adapter that runs a [`BlockingService`] on the tokio blocking thread pool.
///
/// Each call dispatches the work via [`tokio::task::spawn_blocking`] and yields a future that
/// resolves when the blocking task completes. A child [`CancellationToken`] is derived per call
/// — from the parent token supplied at construction if any, otherwise standalone — and the
/// adapter future holds a [`DropGuard`] on it. Dropping the future before it resolves cancels
/// the child token immediately, so timeouts, client disconnects, and other upstream
/// cancellations propagate cooperatively into the blocking thread without ghost threads.
///
/// Construct directly when wiring the adapter manually; the `ServiceBuilderExt::blocking_service`
/// terminal combinator is preferred for the common case of building it inside a tower
/// middleware chain.
///
/// # Example
///
/// ```
/// use apollo_blocking::{BlockingServiceAdapter, CancellationToken};
///
/// let adapter = BlockingServiceAdapter::new(
///     "expensive_op",
///     |req: u32, _ct: CancellationToken| -> Result<u32, std::convert::Infallible> {
///         Ok(req * 2)
///     },
///     None,
/// );
/// # let _: BlockingServiceAdapter<_> = adapter;
/// ```
pub struct BlockingServiceAdapter<B> {
    name: &'static str,
    inner: B,
    parent: Option<CancellationToken>,
}

impl<B> BlockingServiceAdapter<B> {
    /// Construct an adapter.
    ///
    /// The `name` identifies this adapter instance in traces and metrics so operators can
    /// distinguish multiple blocking services running in the same process.
    ///
    /// Pass `Some(token)` when you need external cancellation — typically a graceful-shutdown
    /// token — to propagate into in-flight blocking tasks. Pass `None` for the common case;
    /// the per-call drop guard still cancels the child token on future drop.
    pub fn new(name: &'static str, inner: B, parent: Option<CancellationToken>) -> Self {
        Self {
            name,
            inner,
            parent,
        }
    }
}

impl<B: Clone> Clone for BlockingServiceAdapter<B> {
    fn clone(&self) -> Self {
        Self {
            name: self.name,
            inner: self.inner.clone(),
            parent: self.parent.clone(),
        }
    }
}

impl<B> fmt::Debug for BlockingServiceAdapter<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlockingServiceAdapter")
            .field("name", &self.name)
            .field("has_parent_token", &self.parent.is_some())
            .finish()
    }
}

impl<B, Req> Service<Req> for BlockingServiceAdapter<B>
where
    B: BlockingService<Req> + Clone + Send + 'static,
    Req: Send + 'static,
    B::Response: Send + 'static,
    B::Error: Send + 'static,
{
    type Response = B::Response;
    type Error = BlockingError<B::Error>;
    type Future = BlockingFuture<B::Response, B::Error>;

    /// Always [`Poll::Ready`]. The adapter does not back-pressure on its own; compose with a
    /// concurrency-limit layer when bounded admission is required.
    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Req) -> Self::Future {
        let child = match &self.parent {
            Some(parent) => parent.child_token(),
            None => CancellationToken::new(),
        };
        let drop_guard = child.clone().drop_guard();

        let inner = self.inner.clone();
        let join = tokio::task::spawn_blocking(move || inner.call(req, child));

        BlockingFuture {
            join,
            _drop_guard: drop_guard,
        }
    }
}

pin_project! {
    /// Future returned by [`BlockingServiceAdapter`].
    ///
    /// Resolves to the inner service's `Result` once the blocking task completes. Dropping this
    /// future before it resolves cancels the per-call child cancellation token via the embedded
    /// drop guard.
    pub struct BlockingFuture<R, E> {
        #[pin]
        join: JoinHandle<Result<R, E>>,
        // The drop guard cancels the child token when this future is dropped before completing.
        // Held by the future, not the adapter, so cancellation tracks the lifetime of one call
        // even though the adapter is cloned and reused across many calls.
        _drop_guard: DropGuard,
    }
}

impl<R, E> std::future::Future for BlockingFuture<R, E> {
    type Output = Result<R, BlockingError<E>>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();
        match ready!(this.join.poll(cx)) {
            Ok(Ok(response)) => Poll::Ready(Ok(response)),
            Ok(Err(error)) => Poll::Ready(Err(BlockingError::Inner(error))),
            // JoinError covers panics and runtime-shutdown task aborts. Both surface as
            // BlockingError::Panicked so the async caller never observes a panic directly.
            Err(_) => Poll::Ready(Err(BlockingError::Panicked)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use tower::ServiceExt;

    #[tokio::test]
    async fn returns_inner_response_on_success() {
        let adapter = BlockingServiceAdapter::new(
            "test",
            |req: u32, _ct: CancellationToken| -> Result<u32, std::convert::Infallible> {
                Ok(req + 1)
            },
            None,
        );

        let response = adapter.oneshot(41).await.unwrap();

        assert_eq!(response, 42);
    }

    #[tokio::test]
    async fn surfaces_inner_error() {
        let adapter = BlockingServiceAdapter::new(
            "test",
            |_req: (), _ct: CancellationToken| -> Result<(), &'static str> { Err("nope") },
            None,
        );

        let err = adapter.oneshot(()).await.unwrap_err();

        assert!(matches!(err, BlockingError::Inner("nope")));
    }

    #[tokio::test]
    async fn panic_in_blocking_task_returns_panicked() {
        let adapter = BlockingServiceAdapter::new(
            "test",
            |_req: (), _ct: CancellationToken| -> Result<(), std::convert::Infallible> {
                panic!("kaboom");
            },
            None,
        );

        let err = adapter.oneshot(()).await.unwrap_err();

        assert!(matches!(err, BlockingError::Panicked));
    }

    #[tokio::test]
    async fn poll_ready_is_immediate() {
        let mut adapter = BlockingServiceAdapter::new(
            "test",
            |req: u32, _ct: CancellationToken| -> Result<u32, std::convert::Infallible> { Ok(req) },
            None,
        );

        // ready_oneshot expects Poll::Ready on the first call.
        let ready = adapter.ready().await.unwrap();
        let response = ready.call(7).await.unwrap();
        assert_eq!(response, 7);
    }

    #[tokio::test]
    async fn dropping_future_cancels_child_token() {
        let started = Arc::new(AtomicBool::new(false));
        let saw_cancel = Arc::new(AtomicBool::new(false));

        let svc = {
            let started = Arc::clone(&started);
            let saw_cancel = Arc::clone(&saw_cancel);
            move |_req: (), ct: CancellationToken| -> Result<(), std::convert::Infallible> {
                started.store(true, Ordering::SeqCst);
                // Spin until the token fires (would-be CPU-bound work).
                while !ct.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                saw_cancel.store(true, Ordering::SeqCst);
                Ok(())
            }
        };

        let mut adapter = BlockingServiceAdapter::new("test", svc, None);
        let future = adapter.call(());

        // Wait until the blocking thread is actually running before we drop the future,
        // otherwise the test could race past the spin loop.
        while !started.load(Ordering::SeqCst) {
            tokio::task::yield_now().await;
        }

        drop(future);

        // The blocking thread keeps running; tokio cannot abort it. We assert the token fires
        // by waiting for the blocking thread to observe it. Time out generously.
        for _ in 0..1000 {
            if saw_cancel.load(Ordering::SeqCst) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("blocking task did not observe child token cancellation");
    }

    #[tokio::test]
    async fn parent_token_cancels_child() {
        let parent = CancellationToken::new();
        let observed = Arc::new(AtomicBool::new(false));

        let svc = {
            let observed = Arc::clone(&observed);
            move |_req: (), ct: CancellationToken| -> Result<(), std::convert::Infallible> {
                while !ct.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                observed.store(true, Ordering::SeqCst);
                Ok(())
            }
        };

        let adapter = BlockingServiceAdapter::new("test", svc, Some(parent.clone()));
        let task = tokio::spawn(adapter.oneshot(()));

        // Give the blocking thread time to enter its spin loop.
        tokio::time::sleep(Duration::from_millis(20)).await;
        parent.cancel();

        task.await.unwrap().unwrap();
        assert!(observed.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn clone_independent_of_inner_state() {
        let adapter = BlockingServiceAdapter::new(
            "test",
            |req: u32, _ct: CancellationToken| -> Result<u32, std::convert::Infallible> {
                Ok(req * 10)
            },
            None,
        );
        let cloned = adapter.clone();

        let a = adapter.oneshot(1).await.unwrap();
        let b = cloned.oneshot(2).await.unwrap();

        assert_eq!(a, 10);
        assert_eq!(b, 20);
    }

    #[test]
    fn debug_does_not_require_inner_debug() {
        struct NotDebug;
        impl BlockingService<()> for NotDebug {
            type Response = ();
            type Error = std::convert::Infallible;
            fn call(
                &self,
                _req: (),
                _ct: CancellationToken,
            ) -> Result<Self::Response, Self::Error> {
                Ok(())
            }
        }

        let adapter = BlockingServiceAdapter::new("named", NotDebug, None);
        let s = format!("{adapter:?}");
        assert!(s.contains("BlockingServiceAdapter"));
        assert!(s.contains("named"));
    }
}
