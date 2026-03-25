use opentelemetry::KeyValue;
use opentelemetry::metrics::UpDownCounter;

/// Increments an [`UpDownCounter<T>`] on construction and decrements it on drop.
///
/// Useful for tracking the number of active connections or in-flight requests.
///
/// # Example
///
/// ```
/// # use opentelemetry::metrics::UpDownCounter;
/// # use apollo_opentelemetry::metrics::UpDownCounterExt;
/// # async fn process() {}
/// async fn handle(counter: UpDownCounter<i64>) {
///     let _guard = counter.add_active([]);
///
///     process().await; // future may be cancelled here — guard still decrements on drop
/// }
/// # fn main() {}
/// ```
#[must_use]
pub struct ActiveGuard<T: From<i8>> {
    counter: UpDownCounter<T>,
    attributes: Vec<KeyValue>,
}

impl<T: From<i8>> ActiveGuard<T> {
    /// Create a new guard, immediately incrementing the counter by 1.
    pub fn new(counter: UpDownCounter<T>, attributes: impl Into<Vec<KeyValue>>) -> Self {
        let attributes = attributes.into();
        counter.add(T::from(1_i8), &attributes);
        Self {
            counter,
            attributes,
        }
    }
}

impl<T: From<i8>> Drop for ActiveGuard<T> {
    fn drop(&mut self) {
        self.counter.add(T::from(-1_i8), &self.attributes);
    }
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
    use opentelemetry::global;

    use super::ActiveGuard;

    #[test]
    fn increments_on_new_decrements_on_drop() {
        let ctx = TelemetryContext::new();
        let counter = global::meter_provider()
            .meter("test")
            .i64_up_down_counter("test.active")
            .build();

        let guard = ActiveGuard::new(counter, []);

        assert_metrics_snapshot!(ctx, @r"
        - name: test.active
          data:
            type: Sum
            data_points:
              - value: 1
            is_monotonic: false
            temporality: Cumulative
        ");

        drop(guard);

        assert_metrics_snapshot!(ctx, @r"
        - name: test.active
          data:
            type: Sum
            data_points:
              - value: 0
            is_monotonic: false
            temporality: Cumulative
        ");
    }
}
