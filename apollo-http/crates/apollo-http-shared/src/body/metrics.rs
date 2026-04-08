use std::sync::{Arc, Mutex};

use apollo_opentelemetry::metrics::RecordValueGuard;
use opentelemetry::KeyValue;

/// Shared handle to a body-size histogram that records on last drop.
///
/// Clonable so that both [`CountingBody`](crate::body::CountingBody) and the call site can hold a
/// reference. The histogram records once when the last clone is dropped, capturing whatever
/// attributes have been set by then.
///
/// When constructed via [`noop`](BodySizeGuard::noop), all operations are no-ops and nothing is
/// recorded.
#[derive(Clone)]
pub struct BodySizeGuard(Option<Arc<Mutex<RecordValueGuard<f64>>>>);

impl std::fmt::Debug for BodySizeGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("BodySizeGuard")
            .field(&self.0.as_ref().map(|_| "active"))
            .finish()
    }
}

impl BodySizeGuard {
    /// Creates an active guard wrapping `guard`. Records to the histogram on last drop.
    pub fn new(guard: Option<RecordValueGuard<f64>>) -> Self {
        Self(guard.map(|g| Arc::new(Mutex::new(g))))
    }

    /// Creates a no-op guard that records nothing.
    pub fn noop() -> Self {
        Self(None)
    }

    /// Adds or replaces an attribute that will be included when the value is recorded.
    pub fn set(&self, kv: KeyValue) {
        if let Some(inner) = &self.0 {
            inner.lock().unwrap().set(kv);
        }
    }

    /// Sets the value to record on last drop.
    pub fn value(&self, v: f64) {
        if let Some(inner) = &self.0 {
            inner.lock().unwrap().value(v);
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry::metrics::HistogramExt;
    use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
    use opentelemetry::{KeyValue, global};

    use super::BodySizeGuard;

    fn make_guard() -> BodySizeGuard {
        BodySizeGuard::new(Some(
            global::meter_provider()
                .meter("test")
                .f64_histogram("test.body.size")
                .build()
                .record_on_drop(0.0, []),
        ))
    }

    /// A noop guard does not affect the recorded value: the real guard records 0, not
    /// the value set on the noop.
    #[test]
    fn noop_does_not_record() {
        let ctx = TelemetryContext::new();
        let real = make_guard();
        let noop = BodySizeGuard::noop();
        noop.set(KeyValue::new("foo", "bar"));
        noop.value(9999.0);
        drop(noop);
        drop(real);
        assert_metric!(ctx, "test.body.size", sum: 0.0);
    }

    #[test]
    fn active_guard_records_on_drop() {
        let ctx = TelemetryContext::new();
        let guard = make_guard();
        guard.value(99.0);
        drop(guard);
        assert_metric!(ctx, "test.body.size", sum: 99.0);
    }

    /// Value set on a clone is visible when the last clone is dropped.
    #[test]
    fn clone_shares_value_with_original() {
        let ctx = TelemetryContext::new();
        let guard = make_guard();
        let clone = guard.clone();
        clone.value(7.0);
        drop(clone);
        drop(guard);
        assert_metric!(ctx, "test.body.size", sum: 7.0);
    }
}
