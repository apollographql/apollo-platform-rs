//! Body wrappers that enforce per-chunk and total read deadlines.

use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;

use http_body::Body;
use http_body::Frame;
use http_body::SizeHint;
use tokio::sync::oneshot;
use tower::BoxError;

use crate::metrics::ReadTimeoutCounter;

/// Which deadline terminated a body read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimeoutKind {
    /// The gap between consecutive chunks exceeded the per-chunk deadline.
    PerChunk(Duration),
    /// The total time to stream the body exceeded the total deadline.
    Total(Duration),
}

/// Error returned by [`ResponseTimedBody`] when a read deadline fires.
#[derive(Debug, thiserror::Error)]
pub enum ReadTimeoutError {
    /// The gap between consecutive chunks exceeded the per-chunk deadline.
    #[error("body read stalled: no chunk arrived within {0:?}")]
    PerChunk(Duration),
    /// The total time to stream the body exceeded the total deadline.
    #[error("body read timed out: total deadline of {0:?} exceeded")]
    Total(Duration),
}

impl From<TimeoutKind> for ReadTimeoutError {
    fn from(kind: TimeoutKind) -> Self {
        match kind {
            TimeoutKind::PerChunk(d) => Self::PerChunk(d),
            TimeoutKind::Total(d) => Self::Total(d),
        }
    }
}

/// Outcome of a [`TimeoutObserver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimeoutOutcome {
    /// A deadline fired.
    Fired(TimeoutKind),
    /// The body completed or was dropped before any deadline fired.
    NotFired,
}

pin_project_lite::pin_project! {
    /// An [`http_body::Body`] wrapper for request bodies that pauses streaming once a read
    /// deadline fires and signals the paired [`TimeoutObserver`].
    ///
    /// Call [`TimedBody::new`] to obtain the body wrapper and the observer together. The
    /// service layer polls the observer alongside the inner service future and short-circuits
    /// with a 408 error when the observer resolves.
    ///
    /// Both deadlines are optional and independent. When both are set, whichever fires first
    /// terminates the read.
    pub struct TimedBody<B> {
        #[pin]
        inner: B,
        total_deadline: Option<Pin<Box<tokio::time::Sleep>>>,
        total_duration: Option<Duration>,
        per_chunk_sleep: Option<Pin<Box<tokio::time::Sleep>>>,
        per_chunk_duration: Option<Duration>,
        // `Some` until a deadline fires or the body completes. Dropping without sending
        // signals the observer that the body finished within its deadlines.
        signal: Option<oneshot::Sender<TimeoutKind>>,
        counter: ReadTimeoutCounter,
    }
}

impl<B> TimedBody<B> {
    /// Wraps `inner` with read deadline timers.
    ///
    /// Both `per_chunk` and `total` are optional. When neither is `Some`, the body streams
    /// with no additional timeout. When both are `Some`, whichever fires first terminates
    /// the read.
    pub(super) fn new(
        inner: B,
        per_chunk: Option<Duration>,
        total: Option<Duration>,
        counter: ReadTimeoutCounter,
    ) -> (Self, TimeoutObserver) {
        let (tx, rx) = oneshot::channel();
        (
            Self {
                inner,
                total_deadline: total.map(|d| Box::pin(tokio::time::sleep(d))),
                total_duration: total,
                per_chunk_sleep: per_chunk.map(|d| Box::pin(tokio::time::sleep(d))),
                per_chunk_duration: per_chunk,
                signal: Some(tx),
                counter,
            },
            TimeoutObserver { rx },
        )
    }
}

impl<B: Body> Body for TimedBody<B> {
    type Data = B::Data;
    type Error = B::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.project();

        // Once a deadline fires, the body pauses permanently. The service layer observes the
        // signal and short-circuits with a timeout error; further polls on this body should
        // never occur in normal usage.
        if this.signal.is_none() {
            return Poll::Pending;
        }

        match this.inner.poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if frame.is_data() {
                    reset_per_chunk(this.per_chunk_sleep, *this.per_chunk_duration);
                }
                Poll::Ready(Some(Ok(frame)))
            }
            // End-of-stream or inner body error — propagate as-is.
            Poll::Ready(other) => Poll::Ready(other),
            Poll::Pending => {
                if let Some(kind) = check_timers(
                    this.total_deadline,
                    *this.total_duration,
                    this.per_chunk_sleep,
                    *this.per_chunk_duration,
                    cx,
                ) {
                    this.counter.record(kind);
                    fire_signal(this.signal, kind);
                }
                Poll::Pending
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.signal.is_some() && self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        if self.signal.is_some() {
            self.inner.size_hint()
        } else {
            SizeHint::default()
        }
    }
}

/// A future that resolves when the [`TimedBody`] it observes hits a deadline or the body
/// completes.
#[must_use = "TimeoutObserver must be polled to detect deadline expiry"]
pub(crate) struct TimeoutObserver {
    rx: oneshot::Receiver<TimeoutKind>,
}

impl std::future::Future for TimeoutObserver {
    type Output = TimeoutOutcome;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Ok(kind)) => Poll::Ready(TimeoutOutcome::Fired(kind)),
            // Sender dropped without sending — body completed without hitting a deadline.
            Poll::Ready(Err(_)) => Poll::Ready(TimeoutOutcome::NotFired),
        }
    }
}

pin_project_lite::pin_project! {
    /// An [`http_body::Body`] wrapper for response bodies that returns a [`ReadTimeoutError`]
    /// when a read deadline fires.
    ///
    /// Call [`ResponseTimedBody::new`] to create the wrapper. On a deadline, `poll_frame`
    /// returns `Poll::Ready(Some(Err(ReadTimeoutError { .. })))` so the error propagates
    /// naturally to whoever reads the body.
    ///
    /// Both deadlines are optional and independent. When both are set, whichever fires first
    /// terminates the read.
    pub struct ResponseTimedBody<B> {
        #[pin]
        inner: B,
        total_deadline: Option<Pin<Box<tokio::time::Sleep>>>,
        total_duration: Option<Duration>,
        per_chunk_sleep: Option<Pin<Box<tokio::time::Sleep>>>,
        per_chunk_duration: Option<Duration>,
        timed_out: Option<TimeoutKind>,
        counter: ReadTimeoutCounter,
    }
}

impl<B> ResponseTimedBody<B> {
    /// Wraps `inner` with read deadline timers.
    ///
    /// Both `per_chunk` and `total` are optional. When neither is `Some`, the body streams
    /// with no additional timeout. When both are `Some`, whichever fires first terminates
    /// the read.
    pub(super) fn new(
        inner: B,
        per_chunk: Option<Duration>,
        total: Option<Duration>,
        counter: ReadTimeoutCounter,
    ) -> Self {
        Self {
            inner,
            total_deadline: total.map(|d| Box::pin(tokio::time::sleep(d))),
            total_duration: total,
            per_chunk_sleep: per_chunk.map(|d| Box::pin(tokio::time::sleep(d))),
            per_chunk_duration: per_chunk,
            timed_out: None,
            counter,
        }
    }
}

impl<B> Body for ResponseTimedBody<B>
where
    B: Body,
    B::Error: Into<BoxError>,
{
    type Data = B::Data;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.project();

        if let Some(kind) = *this.timed_out {
            return Poll::Ready(Some(Err(Box::new(ReadTimeoutError::from(kind)))));
        }

        match this.inner.poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if frame.is_data() {
                    reset_per_chunk(this.per_chunk_sleep, *this.per_chunk_duration);
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(Some(Err(e))) => Poll::Ready(Some(Err(e.into()))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => {
                if let Some(kind) = check_timers(
                    this.total_deadline,
                    *this.total_duration,
                    this.per_chunk_sleep,
                    *this.per_chunk_duration,
                    cx,
                ) {
                    this.counter.record(kind);
                    *this.timed_out = Some(kind);
                    return Poll::Ready(Some(Err(Box::new(ReadTimeoutError::from(kind)))));
                }
                Poll::Pending
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.timed_out.is_none() && self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        if self.timed_out.is_none() {
            self.inner.size_hint()
        } else {
            SizeHint::default()
        }
    }
}

/// Polls `total` then `per_chunk`; returns the kind of whichever fires first, or `None`.
fn check_timers(
    total: &mut Option<Pin<Box<tokio::time::Sleep>>>,
    total_duration: Option<Duration>,
    per_chunk: &mut Option<Pin<Box<tokio::time::Sleep>>>,
    per_chunk_duration: Option<Duration>,
    cx: &mut Context<'_>,
) -> Option<TimeoutKind> {
    if let Some(sleep) = total.as_mut()
        && sleep.as_mut().poll(cx).is_ready()
    {
        return Some(TimeoutKind::Total(total_duration.unwrap()));
    }
    if let Some(sleep) = per_chunk.as_mut()
        && sleep.as_mut().poll(cx).is_ready()
    {
        return Some(TimeoutKind::PerChunk(per_chunk_duration.unwrap()));
    }
    None
}

/// Resets the per-chunk sleep deadline in-place.
fn reset_per_chunk(
    per_chunk_sleep: &mut Option<Pin<Box<tokio::time::Sleep>>>,
    per_chunk_duration: Option<Duration>,
) {
    if let Some(dur) = per_chunk_duration
        && let Some(sleep) = per_chunk_sleep
    {
        sleep.as_mut().reset(tokio::time::Instant::now() + dur);
    }
}

/// Sends `kind` through `signal`, consuming it.
fn fire_signal(signal: &mut Option<oneshot::Sender<TimeoutKind>>, kind: TimeoutKind) {
    if let Some(tx) = signal.take() {
        let _ = tx.send(kind);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::convert::Infallible;
    use std::pin::Pin;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;
    use std::time::Duration;

    use bytes::Bytes;
    use http_body::Body;
    use http_body::Frame;
    use http_body_util::BodyExt as _;
    use http_body_util::Full;

    use super::ReadTimeoutError;
    use super::ResponseTimedBody;
    use super::TimedBody;
    use super::TimeoutKind;
    use super::TimeoutOutcome;
    use crate::metrics::ReadTimeoutCounter;
    use crate::metrics::ReadTimeoutDirection;

    fn req_counter() -> ReadTimeoutCounter {
        ReadTimeoutCounter::new(ReadTimeoutDirection::Request)
    }

    fn resp_counter() -> ReadTimeoutCounter {
        ReadTimeoutCounter::new(ReadTimeoutDirection::Response)
    }

    /// A body that never yields any frames.
    struct NeverBody;

    impl Body for NeverBody {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            Poll::Pending
        }
    }

    /// A body that yields a fixed sequence of frames immediately, then hangs.
    struct SequenceBody {
        frames: VecDeque<Frame<Bytes>>,
    }

    impl SequenceBody {
        fn new(frames: impl IntoIterator<Item = Frame<Bytes>>) -> Self {
            Self {
                frames: frames.into_iter().collect(),
            }
        }
    }

    impl Body for SequenceBody {
        type Data = Bytes;
        type Error = Infallible;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            match self.frames.pop_front() {
                Some(frame) => Poll::Ready(Some(Ok(frame))),
                None => Poll::Pending,
            }
        }
    }

    #[tokio::test]
    async fn timed_body_without_deadlines_reads_normally() {
        let inner = Full::new(Bytes::from_static(b"hello world"));
        let (body, observer) = TimedBody::new(inner, None, None, req_counter());

        let collected = body.collect().await.unwrap().to_bytes();

        assert_eq!(collected, b"hello world".as_slice());
        assert_eq!(observer.await, TimeoutOutcome::NotFired);
    }

    #[tokio::test]
    async fn per_chunk_timeout_fires_when_no_data_arrives() {
        tokio::time::pause();

        let (timed_body, observer) =
            TimedBody::new(NeverBody, Some(Duration::from_secs(5)), None, req_counter());
        let mut timed_body = std::pin::pin!(timed_body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // First poll arms the per-chunk timer.
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        tokio::time::advance(Duration::from_secs(6)).await;

        // Second poll detects the expired timer and fires the signal.
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        assert!(matches!(
            observer.await,
            TimeoutOutcome::Fired(TimeoutKind::PerChunk(_))
        ));
    }

    #[tokio::test]
    async fn total_timeout_fires_when_no_data_arrives() {
        tokio::time::pause();

        let (timed_body, observer) = TimedBody::new(
            NeverBody,
            None,
            Some(Duration::from_secs(30)),
            req_counter(),
        );
        let mut timed_body = std::pin::pin!(timed_body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        tokio::time::advance(Duration::from_secs(31)).await;

        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        assert!(matches!(
            observer.await,
            TimeoutOutcome::Fired(TimeoutKind::Total(_))
        ));
    }

    #[tokio::test]
    async fn total_wins_when_both_deadlines_set_and_total_is_shorter() {
        tokio::time::pause();

        // total < per_chunk — total should fire first.
        let (timed_body, observer) = TimedBody::new(
            NeverBody,
            Some(Duration::from_secs(30)),
            Some(Duration::from_secs(5)),
            req_counter(),
        );
        let mut timed_body = std::pin::pin!(timed_body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        tokio::time::advance(Duration::from_secs(6)).await;

        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        assert!(matches!(
            observer.await,
            TimeoutOutcome::Fired(TimeoutKind::Total(_))
        ));
    }

    #[tokio::test]
    async fn per_chunk_timer_resets_after_data_frame() {
        tokio::time::pause();

        // per_chunk = 5s; one frame arrives at t=0, resetting the timer to expire at t=5s.
        // At t=4s the timer must not have fired.
        let body = SequenceBody::new([Frame::data(Bytes::from_static(b"hello"))]);
        let (timed_body, observer) =
            TimedBody::new(body, Some(Duration::from_secs(5)), None, req_counter());
        let mut timed_body = std::pin::pin!(timed_body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // Receive the frame; per-chunk timer resets.
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Ready(Some(Ok(_)))
        ));

        // Advance to t=4s — inside the reset window, timer must not fire.
        tokio::time::advance(Duration::from_secs(4)).await;
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        // Observer must still be pending — the per-chunk timer resets on each data frame, so it
        // has not fired yet at t=4s.
        let waker2 = Waker::noop();
        let mut obs = std::pin::pin!(observer);
        assert!(matches!(
            obs.as_mut().poll(&mut Context::from_waker(waker2)),
            Poll::Pending
        ));

        // Advance to t=6s; the per-chunk timer was reset when the frame arrived at t=0, so it fires at t=5s.
        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        assert!(matches!(
            obs.await,
            TimeoutOutcome::Fired(TimeoutKind::PerChunk(_))
        ));
    }

    #[tokio::test]
    async fn observer_resolves_not_fired_when_body_completes_before_deadline() {
        tokio::time::pause();

        let inner = Full::new(Bytes::from_static(b"fast data"));
        let (body, observer) = TimedBody::new(
            inner,
            Some(Duration::from_secs(60)),
            Some(Duration::from_secs(120)),
            req_counter(),
        );

        let collected = body.collect().await.unwrap().to_bytes();
        assert_eq!(collected, b"fast data".as_slice());

        assert_eq!(observer.await, TimeoutOutcome::NotFired);
    }

    #[tokio::test]
    async fn body_pauses_permanently_after_deadline_fires() {
        tokio::time::pause();

        let (timed_body, _observer) =
            TimedBody::new(NeverBody, Some(Duration::from_secs(5)), None, req_counter());
        let mut timed_body = std::pin::pin!(timed_body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // Arm and fire the timer.
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));
        tokio::time::advance(Duration::from_secs(6)).await;
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));

        // All subsequent polls also return Pending.
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));
        assert!(matches!(
            timed_body.as_mut().poll_frame(&mut cx),
            Poll::Pending
        ));
    }

    #[tokio::test]
    async fn response_timed_body_without_deadlines_reads_normally() {
        let inner = Full::new(Bytes::from_static(b"hello world"));
        let body = ResponseTimedBody::new(inner, None, None, resp_counter());

        let collected = body.collect().await.unwrap().to_bytes();
        assert_eq!(collected, b"hello world".as_slice());
    }

    #[tokio::test]
    async fn response_per_chunk_timeout_returns_error() {
        tokio::time::pause();

        let body = ResponseTimedBody::new(
            NeverBody,
            Some(Duration::from_secs(5)),
            None,
            resp_counter(),
        );
        let mut body = std::pin::pin!(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(6)).await;

        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected error, got {other:?}"),
        };

        let timeout_err = err
            .downcast::<ReadTimeoutError>()
            .expect("ReadTimeoutError");
        assert!(matches!(*timeout_err, ReadTimeoutError::PerChunk(_)));
    }

    #[tokio::test]
    async fn response_total_timeout_returns_error() {
        tokio::time::pause();

        let body = ResponseTimedBody::new(
            NeverBody,
            None,
            Some(Duration::from_secs(30)),
            resp_counter(),
        );
        let mut body = std::pin::pin!(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(31)).await;

        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected error, got {other:?}"),
        };

        let timeout_err = err
            .downcast::<ReadTimeoutError>()
            .expect("ReadTimeoutError");
        assert!(matches!(*timeout_err, ReadTimeoutError::Total(_)));
    }

    #[tokio::test]
    async fn response_timed_out_body_keeps_returning_error() {
        tokio::time::pause();

        let body = ResponseTimedBody::new(
            NeverBody,
            Some(Duration::from_secs(5)),
            None,
            resp_counter(),
        );
        let mut body = std::pin::pin!(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));
        tokio::time::advance(Duration::from_secs(6)).await;

        // Fire the timeout.
        assert!(matches!(
            body.as_mut().poll_frame(&mut cx),
            Poll::Ready(Some(Err(_)))
        ));

        // Subsequent polls keep returning the same error.
        assert!(matches!(
            body.as_mut().poll_frame(&mut cx),
            Poll::Ready(Some(Err(_)))
        ));
    }

    #[tokio::test]
    async fn response_inner_body_error_propagates() {
        use std::io;

        struct ErrorBody;

        impl Body for ErrorBody {
            type Data = Bytes;
            type Error = io::Error;

            fn poll_frame(
                self: Pin<&mut Self>,
                _cx: &mut Context<'_>,
            ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
                Poll::Ready(Some(Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe"))))
            }
        }

        let body = ResponseTimedBody::new(
            ErrorBody,
            Some(Duration::from_secs(5)),
            None,
            resp_counter(),
        );
        let mut body = std::pin::pin!(body);
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected inner error, got {other:?}"),
        };

        // The inner io::Error propagates as a BoxError; it is not a ReadTimeoutError.
        assert!(err.downcast::<ReadTimeoutError>().is_err());
    }

    #[tokio::test]
    async fn response_total_wins_when_both_deadlines_set_and_total_is_shorter() {
        tokio::time::pause();

        // total (5s) < per_chunk (30s) — total should fire first.
        let body = ResponseTimedBody::new(
            NeverBody,
            Some(Duration::from_secs(30)),
            Some(Duration::from_secs(5)),
            resp_counter(),
        );
        let mut body = std::pin::pin!(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        tokio::time::advance(Duration::from_secs(6)).await;

        let result = body.as_mut().poll_frame(&mut cx);
        let err = match result {
            Poll::Ready(Some(Err(e))) => e,
            other => panic!("expected timeout error, got {other:?}"),
        };

        let timeout_err = err
            .downcast::<ReadTimeoutError>()
            .expect("ReadTimeoutError");
        assert!(matches!(*timeout_err, ReadTimeoutError::Total(_)));
    }
}
