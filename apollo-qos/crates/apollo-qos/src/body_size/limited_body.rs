//! Byte-counting [`http_body::Body`] wrapper for body size limiting.

use std::pin::Pin;
use std::task::Context;
use std::task::Poll;

use bytes::Buf;
use http_body::Body;
use http_body::Frame;
use http_body::SizeHint;
use tokio::sync::oneshot;

pin_project_lite::pin_project! {
    /// An [`http_body::Body`] wrapper that counts bytes as they are read and signals once the
    /// cumulative byte count exceeds a configured threshold.
    pub struct LimitedBody<B> {
        #[pin]
        inner: B,
        bytes_read: u64,
        max_bytes: u64,
        // `Some` until the threshold is crossed. After firing, subsequent polls report
        // pending so no further frames reach the consumer.
        signal: Option<oneshot::Sender<()>>,
    }
}

#[cfg_attr(not(test), expect(dead_code))]
impl<B> LimitedBody<B> {
    /// Wraps `inner` with a byte counter and returns a [`BodyLimitObserver`] that fires the moment
    /// the cumulative byte count exceeds `max_bytes` as an inclusive upper-bound.
    ///
    /// # Behaviour
    ///
    /// - Bytes are passed through and counted until the cumulative total exceeds `max_bytes`.
    /// - Trailer frames are forwarded as-is and do not count toward the byte total.
    /// - When a data frame would push the byte count above `max_bytes`, the wrapper fires the
    ///   observer and pauses the stream.
    ///   The over-limit frame itself is not delivered, so no data past the threshold ever reaches
    ///   the consumer of [`LimitedBody`].
    /// - The [`Body::size_hint`] is constrained to `max_bytes`.
    ///
    /// If the body is fully consumed (or dropped) without ever crossing the threshold, the
    /// observer resolves to [`ObserverOutcome::WithinLimit`].
    pub(super) fn new(inner: B, max_bytes: u64) -> (Self, BodyLimitObserver) {
        let (tx, rx) = oneshot::channel();
        (
            Self {
                inner,
                bytes_read: 0,
                max_bytes,
                signal: Some(tx),
            },
            BodyLimitObserver { rx },
        )
    }
}

impl<B> Body for LimitedBody<B>
where
    B: Body,
{
    type Data = B::Data;
    type Error = B::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.project();

        if this.signal.is_none() {
            return Poll::Pending;
        }

        match std::task::ready!(this.inner.poll_frame(cx)) {
            None => Poll::Ready(None),
            Some(Err(e)) => Poll::Ready(Some(Err(e))),
            Some(Ok(frame)) => {
                if let Some(data) = frame.data_ref() {
                    *this.bytes_read = this.bytes_read.saturating_add(data.remaining() as u64);
                    if *this.bytes_read > *this.max_bytes {
                        if let Some(tx) = this.signal.take() {
                            let _ = tx.send(());
                        }
                        return Poll::Pending;
                    }
                }
                Poll::Ready(Some(Ok(frame)))
            }
        }
    }

    fn is_end_stream(&self) -> bool {
        self.signal.is_some() && self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        let mut hint = self.inner.size_hint();
        if hint.lower() >= self.max_bytes {
            hint.set_exact(self.max_bytes)
        } else if let Some(max) = hint.upper() {
            hint.set_upper(self.max_bytes.min(max))
        } else {
            hint.set_upper(self.max_bytes)
        }
        hint
    }
}

/// A future that resolves once the [`LimitedBody`] it observes records its byte total crossing the
/// configured threshold. Created by [`LimitedBody::new`].
///
/// If the body is consumed (or dropped) before crossing the threshold, the observer resolves to
/// [`ObserverOutcome::WithinLimit`].
#[must_use = "BodyLimitObserver must be awaited to detect a threshold crossing"]
pub(crate) struct BodyLimitObserver {
    rx: oneshot::Receiver<()>,
}

/// Outcome reported by a [`BodyLimitObserver`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub(crate) enum ObserverOutcome {
    /// The body crossed the configured byte threshold.
    Exceeded,
    /// The body was fully consumed (or dropped) without crossing the threshold.
    WithinLimit,
}

impl std::future::Future for BodyLimitObserver {
    type Output = ObserverOutcome;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Pending => Poll::Pending,
            // If the sender signaled, we exceeded the limit
            Poll::Ready(Ok(())) => Poll::Ready(ObserverOutcome::Exceeded),
            // If the sender was _dropped_ without being signaled, we stayed under the limit
            Poll::Ready(Err(_)) => Poll::Ready(ObserverOutcome::WithinLimit),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::pin::Pin;
    use std::task::Context;
    use std::task::Poll;
    use std::task::Waker;

    use bytes::Bytes;
    use http::HeaderMap;
    use http::HeaderValue;
    use http_body::Body;
    use http_body::Frame;
    use http_body::SizeHint;
    use http_body_util::BodyExt as _;
    use http_body_util::Full;

    use super::LimitedBody;
    use super::ObserverOutcome;

    /// A test body that emits a fixed sequence of frames with a configurable size hint.
    struct TestBody {
        frames: VecDeque<Frame<Bytes>>,
        size_hint: SizeHint,
    }

    impl TestBody {
        fn new(frames: impl IntoIterator<Item = Frame<Bytes>>) -> Self {
            Self {
                frames: frames.into_iter().collect(),
                size_hint: SizeHint::default(),
            }
        }

        fn with_size_hint(mut self, hint: SizeHint) -> Self {
            self.size_hint = hint;
            self
        }
    }

    impl Body for TestBody {
        type Data = Bytes;
        type Error = std::convert::Infallible;

        fn poll_frame(
            mut self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
        ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
            Poll::Ready(self.frames.pop_front().map(Ok))
        }

        fn size_hint(&self) -> SizeHint {
            self.size_hint.clone()
        }
    }

    #[tokio::test]
    async fn body_within_limit_reads_to_completion() {
        let inner = Full::new(Bytes::from_static(b"hello world"));
        let (body, observer) = LimitedBody::new(inner, 1024);

        let collected = body.collect().await.unwrap().to_bytes();

        assert_eq!(collected, b"hello world".as_slice());
        assert_eq!(observer.await, ObserverOutcome::WithinLimit);
    }

    #[tokio::test]
    async fn body_exactly_at_limit_passes_through() {
        let inner = Full::new(Bytes::from_static(b"hello"));
        let (body, observer) = LimitedBody::new(inner, 5);

        let collected = body.collect().await.unwrap().to_bytes();

        assert_eq!(collected, b"hello".as_slice());
        assert_eq!(observer.await, ObserverOutcome::WithinLimit);
    }

    #[tokio::test]
    async fn body_one_byte_over_limit_fires_observer() {
        let inner = Full::new(Bytes::from_static(b"hello!"));
        let (body, observer) = LimitedBody::new(inner, 5);
        let mut body = Box::pin(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));
        assert!(!body.as_mut().is_end_stream());

        assert_eq!(observer.await, ObserverOutcome::Exceeded);
    }

    #[tokio::test]
    async fn observer_fires_at_threshold_crossing_frame() {
        // 50 + 50 + 50 byte frames; limit 75. The first frame fits; the second crosses the
        // threshold and must not be delivered.
        let inner = TestBody::new([
            Frame::data(Bytes::from(vec![b'a'; 50])),
            Frame::data(Bytes::from(vec![b'b'; 50])),
            Frame::data(Bytes::from(vec![b'c'; 50])),
        ]);
        let (body, observer) = LimitedBody::new(inner, 75);
        let mut body = Box::pin(body);

        let first = body.as_mut().frame().await.unwrap().unwrap();
        assert_eq!(first.data_ref().unwrap().as_ref(), &[b'a'; 50]);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        assert_eq!(observer.await, ObserverOutcome::Exceeded);
    }

    #[tokio::test]
    async fn body_reports_pending_after_exceeding() {
        let inner = TestBody::new([Frame::data(Bytes::from(vec![b'x'; 100]))]);
        let (body, _observer) = LimitedBody::new(inner, 50);
        let mut body = Box::pin(body);

        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);

        // Drive the wrapper past the threshold; the over-limit frame is dropped and we pause.
        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        // Subsequent polls also report pending.
        assert!(matches!(body.as_mut().poll_frame(&mut cx), Poll::Pending));

        // is_end_stream reflects the inner body, not the wrapper's paused state.
        assert!(!body.is_end_stream());
    }

    #[tokio::test]
    async fn forwards_trailers() {
        let mut trailers = HeaderMap::new();
        trailers.insert("x-trailer", HeaderValue::from_static("yes"));

        let inner = TestBody::new([
            Frame::data(Bytes::from_static(b"data")),
            Frame::trailers(trailers.clone()),
        ]);
        let (body, _observer) = LimitedBody::new(inner, 1024);

        let collected = body.collect().await.unwrap();
        assert_eq!(collected.trailers().cloned().unwrap(), trailers);
    }

    #[tokio::test]
    async fn trailer_frames_do_not_count_toward_byte_total() {
        let mut trailers = HeaderMap::new();
        trailers.insert("x-trailer", HeaderValue::from_static("ok"));

        // Data is exactly at the limit; trailers must not push us over.
        let inner = TestBody::new([
            Frame::data(Bytes::from_static(b"hello")),
            Frame::trailers(trailers.clone()),
        ]);
        let (body, observer) = LimitedBody::new(inner, 5);

        let collected = body.collect().await.unwrap();
        assert_eq!(collected.trailers().cloned().unwrap(), trailers);
        assert_eq!(observer.await, ObserverOutcome::WithinLimit);
    }

    #[tokio::test]
    async fn forwards_size_hint() {
        let inner = TestBody::new([Frame::data(Bytes::from_static(b"abc"))])
            .with_size_hint(SizeHint::with_exact(3));
        let (body, _observer) = LimitedBody::new(inner, 1024);

        assert_eq!(body.size_hint().exact(), Some(3));
    }

    #[tokio::test]
    async fn caps_size_hint() {
        let inner = TestBody::new([Frame::data(Bytes::from_static(b"abc"))])
            .with_size_hint(SizeHint::with_exact(3));
        let (body, _observer) = LimitedBody::new(inner, 2);

        assert_eq!(body.size_hint().exact(), Some(2));
    }

    #[tokio::test]
    async fn observer_resolves_when_body_dropped_before_completion() {
        let inner = Full::new(Bytes::from_static(b"hello"));
        let (body, observer) = LimitedBody::new(inner, 1024);
        drop(body);
        assert_eq!(observer.await, ObserverOutcome::WithinLimit);
    }
}
