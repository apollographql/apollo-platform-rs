use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};

use bytes::Bytes;
use http_body::{Body, Frame, SizeHint};
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry::{Context as OtelContext, KeyValue};
use opentelemetry_semantic_conventions::attribute as semconv;
use tower::BoxError;

#[doc(hidden)]
pub mod metrics;

pub use metrics::BodySizeGuard;

use crate::protocol::{ProtocolVersionCell, version_str};

/// Span attribute name + a lazily-bound context for recording body byte counts on drop.
///
/// Create one at request construction time (before the span exists) and clone it into the
/// [`CountingBody`]. Call [`bind`](Self::bind) once the span context becomes available — for
/// HTTP server requests this is on the first poll of the traced future. If [`bind`](Self::bind) is never
/// called, no span attribute is written.
///
/// Cheap to clone: all clones share the same underlying context cell.
#[derive(Clone)]
pub struct BodySpanAttr {
    name: &'static str,
    cx: Arc<OnceLock<OtelContext>>,
}

impl BodySpanAttr {
    /// Creates a new unbound `BodySpanAttr` for the given span attribute name.
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            cx: Arc::new(OnceLock::new()),
        }
    }

    /// Binds the span context. Only the first call takes effect; subsequent calls are no-ops.
    pub fn bind(&self, cx: OtelContext) {
        let _ = self.cx.set(cx);
    }
}

/// Wraps a streaming body, counting bytes as they flow through and holding telemetry guards
/// alive until the body is consumed or dropped.
///
/// The total byte count is recorded to a histogram via the [`BodySizeGuard`] on drop.
/// If the stream yields an error frame, `error.type = "_OTHER"` is added to the recorded
/// attributes. Any guards held in `G` are dropped alongside the body.
///
/// Pass a [`BodySpanAttr`] to also write the byte count as a span attribute on drop.
pub struct CountingBody<B, G = ()> {
    inner: B,
    bytes: u64,
    errored: bool,
    guard: BodySizeGuard,
    _guards: G,
    version: ProtocolVersionCell,
    span_attr: Option<BodySpanAttr>,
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
    /// Pass `guards` to hold additional drop guards alive for the body's lifetime (use `()` if
    /// none are needed). Pass `span_attr` to write the byte count as a span attribute on drop;
    /// the attribute is only written if [`BodySpanAttr::bind`] has been called on the cell.
    pub fn new(
        inner: B,
        guard: BodySizeGuard,
        guards: G,
        version: ProtocolVersionCell,
        span_attr: Option<BodySpanAttr>,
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
                    // Lazily bind the span context on first data frame. This call is made
                    // inside the handler future which runs inside TracedFuture::poll, so
                    // OtelContext::current() is the active request span. `bind()` ignores
                    // subsequent calls, so re-polling is a no-op.
                    if let Some(attr) = &this.span_attr {
                        attr.bind(OtelContext::current());
                    }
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
            semconv::NETWORK_PROTOCOL_VERSION,
            version_str(self.version.get()),
        ));
        if self.errored {
            self.guard.set(KeyValue::new(semconv::ERROR_TYPE, "_OTHER"));
        }
        self.guard.value(self.bytes as f64);
        if let Some(attr) = &self.span_attr
            && let Some(cx) = attr.cx.get()
        {
            cx.span()
                .set_attribute(KeyValue::new(attr.name, self.bytes as i64));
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

    use http::Version;

    use crate::protocol::ProtocolVersionCell;

    use super::{BodySizeGuard, BodySpanAttr, CountingBody};

    fn make_guard() -> BodySizeGuard {
        BodySizeGuard::new(
            global::meter_provider()
                .meter("test")
                .f64_histogram("test.body.size")
                .build()
                .record_on_drop(0.0, []),
        )
    }

    fn make_version() -> ProtocolVersionCell {
        ProtocolVersionCell::new(Version::HTTP_11)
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
        let version = ProtocolVersionCell::new(Version::HTTP_11);
        version.set(Version::HTTP_2);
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

    /// span_attr writes the byte count to the span once the context has been bound.
    #[tokio::test]
    async fn writes_span_attribute_when_bound() {
        let ctx = TelemetryContext::new();
        let span_cx =
            opentelemetry::Context::current_with_span(global::tracer("test").start("test-span"));
        let attr = BodySpanAttr::new("http.response.body.size");
        attr.bind(span_cx.clone());
        let body = CountingBody::new(
            Full::new(Bytes::from("hello")),
            make_guard(),
            (),
            make_version(),
            Some(attr),
        );
        body.collect().await.unwrap();
        // Drop the body first (sets the span attribute), then end the span.
        drop(span_cx);
        assert_span!(ctx, "test-span", "http.response.body.size" = 5_i64);
    }

    /// span_attr is not written when the context has not been bound.
    #[tokio::test]
    async fn no_span_attribute_when_unbound() {
        let ctx = TelemetryContext::new();
        let span_cx =
            opentelemetry::Context::current_with_span(global::tracer("test").start("test-span"));
        let attr = BodySpanAttr::new("http.response.body.size");
        // Deliberately do NOT call attr.bind(...)
        let body = CountingBody::new(
            Full::new(Bytes::from("hello")),
            make_guard(),
            (),
            make_version(),
            Some(attr),
        );
        body.collect().await.unwrap();
        drop(span_cx);
        let spans = ctx.spans();
        let span = spans.iter().find(|s| s.name == "test-span").unwrap();
        assert!(
            !span
                .attributes
                .iter()
                .any(|kv| kv.key.as_str() == "http.response.body.size"),
            "span attribute should not be written when context is unbound"
        );
    }
}
