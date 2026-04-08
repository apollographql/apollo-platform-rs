use std::pin::Pin;
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context as OtelContext, KeyValue};
use tower::BoxError;

#[doc(hidden)]
pub mod metrics;

pub use metrics::BodySizeGuard;

use crate::protocol::ProtocolVersionCell;

/// Wraps a streaming body, counting bytes as they flow through and holding telemetry guards
/// alive until the body is consumed or dropped.
///
/// The total byte count is recorded to a histogram via the [`BodySizeGuard`] on drop.
/// If the stream yields an error frame, `error.type = "_OTHER"` is added to the recorded
/// attributes. Any guards held in `G` are dropped alongside the body.
///
/// If `span_attr` is provided, the byte count is also written to the active span as an integer
/// attribute with the given name (e.g. `"http.client.response.body.size"`).
pub struct CountingBody<B, G = ()> {
    inner: B,
    bytes: u64,
    errored: bool,
    guard: BodySizeGuard,
    _guards: G,
    version: ProtocolVersionCell,
    span_attr: Option<(&'static str, OtelContext)>,
}

impl<B: std::fmt::Debug, G> std::fmt::Debug for CountingBody<B, G> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CountingBody")
            .field("inner", &self.inner)
            .field("bytes", &self.bytes)
            .field("errored", &self.errored)
            .field("guard", &self.guard)
            .finish_non_exhaustive()
    }
}

impl<B, G> CountingBody<B, G> {
    /// Creates a new `CountingBody` wrapping `inner`.
    ///
    /// `span_attr`: if `Some((name, cx))`, the final byte count is written to the span in `cx`
    /// as `cx.span().set_attribute(name, bytes)` on drop.
    pub fn new(
        inner: B,
        guard: BodySizeGuard,
        guards: G,
        version: ProtocolVersionCell,
        span_attr: Option<(&'static str, OtelContext)>,
    ) -> Self {
        Self {
            inner,
            bytes: 0,
            errored: false,
            guard,
            _guards: guards,
            version,
            span_attr,
        }
    }
}

impl<B, G> Body for CountingBody<B, G>
where
    B: Body<Data = Bytes> + Unpin,
    B::Error: Into<BoxError>,
    G: Unpin,
{
    type Data = Bytes;
    type Error = BoxError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => {
                if let Some(data) = frame.data_ref() {
                    this.bytes += data.len() as u64;
                }
                Poll::Ready(Some(Ok(frame)))
            }
            Poll::Ready(Some(Err(e))) => {
                this.errored = true;
                Poll::Ready(Some(Err(e.into())))
            }
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl<B, G> Drop for CountingBody<B, G> {
    fn drop(&mut self) {
        self.guard.set(KeyValue::new(
            "network.protocol.version",
            self.version.get(),
        ));
        if self.errored {
            self.guard.set(KeyValue::new("error.type", "_OTHER"));
        }
        self.guard.value(self.bytes as f64);
        if let Some((name, cx)) = &self.span_attr {
            cx.span()
                .set_attribute(KeyValue::new(*name, self.bytes as i64));
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry::metrics::HistogramExt;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric, assert_span};
    use bytes::Bytes;
    use http_body_util::{BodyExt as _, Full};
    use opentelemetry::global;
    use opentelemetry::trace::{TraceContextExt as _, Tracer as _};

    use crate::protocol::{HTTP_1_1, HTTP_2, ProtocolVersionCell};

    use super::{BodySizeGuard, CountingBody};

    fn make_guard() -> BodySizeGuard {
        BodySizeGuard::new(Some(
            global::meter_provider()
                .meter("test")
                .f64_histogram("test.body.size")
                .build()
                .record_on_drop(0.0, []),
        ))
    }

    fn make_version() -> ProtocolVersionCell {
        ProtocolVersionCell::new(HTTP_1_1)
    }

    /// Dropping the body without reading records zero bytes.
    #[tokio::test]
    async fn records_zero_when_dropped_unread() {
        let ctx = TelemetryContext::new();
        let body = CountingBody::new(
            Full::new(Bytes::from("hello world")),
            make_guard(),
            (),
            make_version(),
            None,
        );
        drop(body);
        assert_metric!(ctx, "test.body.size", sum: 0.0);
    }

    /// Fully consuming the body records the exact byte count.
    #[tokio::test]
    async fn counts_bytes_when_fully_consumed() {
        let ctx = TelemetryContext::new();
        let body = CountingBody::new(
            Full::new(Bytes::from("hello world")),
            make_guard(),
            (),
            make_version(),
            None,
        );
        body.collect().await.unwrap();
        assert_metric!(ctx, "test.body.size", sum: 11.0);
    }

    /// A stream error sets error.type on the recorded metric.
    #[tokio::test]
    async fn records_error_type_on_stream_error() {
        use tower::BoxError;

        let ctx = TelemetryContext::new();
        let err_body = http_body_util::Limited::new(Full::new(Bytes::from("hello")), 0)
            .map_err(BoxError::from)
            .boxed();
        let body = CountingBody::new(err_body, make_guard(), (), make_version(), None);
        let _ = body.collect().await;
        assert_metric!(ctx, "test.body.size", sum: 0.0, "error.type" = "_OTHER");
    }

    /// network.protocol.version is set on the metric from the ProtocolVersionCell.
    #[tokio::test]
    async fn records_protocol_version_attribute() {
        let ctx = TelemetryContext::new();
        let version = ProtocolVersionCell::new(HTTP_1_1);
        version.set(HTTP_2);
        let body = CountingBody::new(
            Full::new(Bytes::from("hi")),
            make_guard(),
            (),
            version,
            None,
        );
        body.collect().await.unwrap();
        assert_metric!(ctx, "test.body.size", sum: 2.0, "network.protocol.version" = "2");
    }

    /// span_attr writes the byte count as an integer attribute on the given span context.
    #[tokio::test]
    async fn writes_span_attribute_when_provided() {
        let ctx = TelemetryContext::new();
        let span_cx =
            opentelemetry::Context::current_with_span(global::tracer("test").start("test-span"));
        let body = CountingBody::new(
            Full::new(Bytes::from("hello")),
            make_guard(),
            (),
            make_version(),
            Some(("http.response.body.size", span_cx.clone())),
        );
        body.collect().await.unwrap();
        // Drop the body first (sets the span attribute), then end the span.
        drop(span_cx);
        assert_span!(ctx, "test-span", "http.response.body.size" = 5_i64);
    }
}
