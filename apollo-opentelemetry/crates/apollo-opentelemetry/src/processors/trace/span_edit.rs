//! A span processor that changes each finished span before passing it on.

use std::fmt::Debug;
use std::marker::PhantomData;
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// A change made to each finished span on its way to a wrapped processor.
pub(crate) trait SpanEdit {
    /// The name the wrapping processor shows in `Debug` output.
    const NAME: &'static str;

    /// Returns the span to pass on, or `None` to drop it.
    fn edit(span: SpanData) -> Option<SpanData>;
}

/// Span processor that applies `E` to each finished span and forwards every other call to the
/// wrapped processor unchanged.
pub(crate) struct SpanEditProcessor<E, P> {
    inner: P,
    edit: PhantomData<fn() -> E>,
}

impl<E: SpanEdit, P: Debug> Debug for SpanEditProcessor<E, P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(E::NAME).field("inner", &self.inner).finish()
    }
}

impl<E, P> SpanEditProcessor<E, P> {
    pub(crate) fn new(inner: P) -> Self {
        Self {
            inner,
            edit: PhantomData,
        }
    }
}

impl<E: SpanEdit, P: SpanProcessor> SpanProcessor for SpanEditProcessor<E, P> {
    fn on_start(&self, span: &mut Span, cx: &Context) {
        self.inner.on_start(span, cx);
    }

    fn on_end(&self, span: SpanData) {
        if let Some(span) = E::edit(span) {
            self.inner.on_end(span);
        }
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.inner.force_flush()
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.inner.shutdown_with_timeout(timeout)
    }

    fn set_resource(&mut self, resource: &Resource) {
        self.inner.set_resource(resource);
    }
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;
    use std::time::SystemTime;

    use opentelemetry::trace::{SpanContext, SpanKind, Status};
    use opentelemetry_sdk::trace::{SpanEvents, SpanLinks};

    use super::super::test_helpers::CapturingProcessor;
    use super::*;

    /// Renames spans called `keep` and drops every other span.
    struct KeepOnly;

    impl SpanEdit for KeepOnly {
        const NAME: &'static str = "KeepOnlyProcessor";

        fn edit(mut span: SpanData) -> Option<SpanData> {
            (span.name == "keep").then(|| {
                span.name = Cow::Borrowed("kept");
                span
            })
        }
    }

    fn span_named(name: &'static str) -> SpanData {
        SpanData {
            span_context: SpanContext::empty_context(),
            parent_span_id: opentelemetry::trace::SpanId::INVALID,
            parent_span_is_remote: false,
            span_kind: SpanKind::Internal,
            name: Cow::Borrowed(name),
            start_time: SystemTime::now(),
            end_time: SystemTime::now(),
            attributes: Vec::new(),
            dropped_attributes_count: 0,
            events: SpanEvents::default(),
            links: SpanLinks::default(),
            status: Status::Unset,
            instrumentation_scope: Default::default(),
        }
    }

    fn make_processor() -> (
        SpanEditProcessor<KeepOnly, CapturingProcessor>,
        CapturingProcessor,
    ) {
        let cap = CapturingProcessor::default();
        (SpanEditProcessor::new(cap.clone()), cap)
    }

    #[test]
    fn passes_on_the_edited_span() {
        let (proc, cap) = make_processor();
        proc.on_end(span_named("keep"));
        let captured = cap.captured();
        assert_eq!(captured.len(), 1);
        assert_eq!(captured[0].name, "kept");
    }

    #[test]
    fn drops_the_span_when_the_edit_returns_none() {
        let (proc, cap) = make_processor();
        proc.on_end(span_named("drop"));
        assert!(cap.captured().is_empty());
    }

    #[test]
    fn debug_names_the_edit_and_its_inner_processor() {
        let (proc, _cap) = make_processor();
        let rendered = format!("{proc:?}");
        assert!(rendered.starts_with("KeepOnlyProcessor"), "got {rendered}");
        assert!(rendered.contains("CapturingProcessor"), "got {rendered}");
    }

    #[test]
    fn delegates_lifecycle_calls_to_its_inner_processor() {
        let (mut proc, cap) = make_processor();

        proc.set_resource(&Resource::builder_empty().build());
        assert!(proc.force_flush().is_ok());
        assert!(proc.shutdown_with_timeout(Duration::from_secs(1)).is_ok());

        assert_eq!(cap.force_flushes(), 1);
        assert_eq!(cap.shutdowns(), 1);
        assert_eq!(cap.resources_set(), 1);
    }
}
