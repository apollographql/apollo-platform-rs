use std::sync::{Arc, Mutex};
use std::time::Duration;

use opentelemetry::Context;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::{Span, SpanData, SpanProcessor};

/// Span processor that collects all spans passed to `on_end`, and counts the lifecycle
/// calls it receives so wrapping processors can be checked for delegating them.
#[derive(Debug, Default, Clone)]
pub(super) struct CapturingProcessor {
    spans: Arc<Mutex<Vec<SpanData>>>,
    force_flushes: Arc<Mutex<usize>>,
    shutdowns: Arc<Mutex<usize>>,
    resources_set: Arc<Mutex<usize>>,
}

impl SpanProcessor for CapturingProcessor {
    fn on_start(&self, _span: &mut Span, _cx: &Context) {}

    fn on_end(&self, span: SpanData) {
        self.spans.lock().unwrap().push(span);
    }

    fn force_flush(&self) -> OTelSdkResult {
        *self.force_flushes.lock().unwrap() += 1;
        Ok(())
    }

    fn shutdown_with_timeout(&self, _timeout: Duration) -> OTelSdkResult {
        *self.shutdowns.lock().unwrap() += 1;
        Ok(())
    }

    fn set_resource(&mut self, _resource: &Resource) {
        *self.resources_set.lock().unwrap() += 1;
    }
}

impl CapturingProcessor {
    pub(super) fn captured(&self) -> Vec<SpanData> {
        self.spans.lock().unwrap().clone()
    }

    pub(super) fn force_flushes(&self) -> usize {
        *self.force_flushes.lock().unwrap()
    }

    pub(super) fn shutdowns(&self) -> usize {
        *self.shutdowns.lock().unwrap()
    }

    pub(super) fn resources_set(&self) -> usize {
        *self.resources_set.lock().unwrap()
    }
}
