use opentelemetry::KeyValue;
use opentelemetry::metrics::Histogram;
use tokio::time::Instant;

/// Records elapsed time in seconds on a [`Histogram<f64>`] on drop.
///
/// Time is read from [`tokio::time::Instant`], so a test can pause and advance it with
/// [`tokio::time::pause`] and [`tokio::time::advance`].
///
/// [`tokio::time::pause`]: https://docs.rs/tokio/latest/tokio/time/fn.pause.html
/// [`tokio::time::advance`]: https://docs.rs/tokio/latest/tokio/time/fn.advance.html
///
/// Attributes can be added or updated at any point before drop via [`set`](Self::set).
/// Recording can be suppressed via [`cancel`](Self::cancel).
///
/// # Example
///
/// ```
/// # use opentelemetry::metrics::Histogram;
/// # use opentelemetry::KeyValue;
/// # use apollo_opentelemetry::metrics::HistogramExt;
/// # async fn process() {}
/// async fn handle(histogram: Histogram<f64>) {
///     let mut guard = histogram.record_duration_on_drop([KeyValue::new("http.method", "GET")]);
///
///     process().await; // future may be cancelled here — guard still records duration on drop
///
///     guard.set(KeyValue::new("http.status", 200_i64));
/// }
/// # fn main() {}
/// ```
#[must_use]
pub struct RecordDurationGuard {
    histogram: Histogram<f64>,
    start: Instant,
    attributes: Vec<KeyValue>,
    cancelled: bool,
}

impl RecordDurationGuard {
    /// Starts timing now.
    pub fn new(histogram: Histogram<f64>, attributes: impl Into<Vec<KeyValue>>) -> Self {
        Self {
            histogram,
            start: Instant::now(),
            attributes: attributes.into(),
            cancelled: false,
        }
    }

    /// Add or update an attribute that will be included when the duration is recorded.
    ///
    /// If an attribute with the same key already exists, it is replaced.
    ///
    /// # Example
    ///
    /// ```
    /// # use opentelemetry::global;
    /// # use opentelemetry::KeyValue;
    /// # use apollo_opentelemetry::metrics::HistogramExt;
    /// # let histogram = global::meter_provider().meter("example").f64_histogram("request.duration").build();
    /// let mut guard = histogram.record_duration_on_drop([]);
    /// guard.set(KeyValue::new("http.status", 200_i64));
    /// ```
    pub fn set(&mut self, kv: KeyValue) {
        if let Some(existing) = self.attributes.iter_mut().find(|a| a.key == kv.key) {
            *existing = kv;
        } else {
            self.attributes.push(kv);
        }
    }

    /// Suppress recording on drop. Use when a different recorder takes over.
    ///
    /// # Example
    ///
    /// ```
    /// # use opentelemetry::global;
    /// # use apollo_opentelemetry::metrics::HistogramExt;
    /// # let histogram = global::meter_provider().meter("example").f64_histogram("request.duration").build();
    /// let mut guard = histogram.record_duration_on_drop([]);
    /// if true /* handled by a more specific timer */ {
    ///     guard.cancel();
    /// }
    /// ```
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }
}

impl Drop for RecordDurationGuard {
    fn drop(&mut self) {
        if !self.cancelled {
            let elapsed = self.start.elapsed().as_secs_f64();
            self.histogram.record(elapsed, &self.attributes);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use apollo_opentelemetry_test::{TelemetryContext, assert_metrics_snapshot};
    use opentelemetry::KeyValue;
    use opentelemetry::global;

    use super::RecordDurationGuard;

    #[tokio::test(start_paused = true)]
    async fn records_on_drop() {
        let ctx = TelemetryContext::new();
        let histogram = global::meter_provider()
            .meter("test")
            .f64_histogram("test.duration")
            .build();

        {
            let _timer = RecordDurationGuard::new(histogram, []);
            tokio::time::advance(Duration::from_millis(1500)).await;
        }

        assert_metrics_snapshot!(ctx, @r"
        - name: test.duration
          data:
            type: Histogram
            data_points:
              - count: 1
                sum: 1.5
                min: 1.5
                max: 1.5
                bounds:
                  - 0
                  - 5
                  - 10
                  - 25
                  - 50
                  - 75
                  - 100
                  - 250
                  - 500
                  - 750
                  - 1000
                  - 2500
                  - 5000
                  - 7500
                  - 10000
                bucket_counts:
                  - 0
                  - 1
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
            temporality: Cumulative
        ");
    }

    #[tokio::test(start_paused = true)]
    async fn cancelled_does_not_record() {
        let ctx = TelemetryContext::new();
        let histogram = global::meter_provider()
            .meter("test")
            .f64_histogram("test.duration")
            .build();

        {
            let mut timer = RecordDurationGuard::new(histogram, []);
            tokio::time::advance(Duration::from_millis(1500)).await;
            timer.cancel();
        }

        assert_metrics_snapshot!(ctx, @"[]");
    }

    #[tokio::test(start_paused = true)]
    async fn set_deduplicates_attribute_by_key() {
        let ctx = TelemetryContext::new();
        let histogram = global::meter_provider()
            .meter("test")
            .f64_histogram("test.duration")
            .build();

        {
            let mut timer = RecordDurationGuard::new(histogram, []);
            tokio::time::advance(Duration::from_millis(1500)).await;
            timer.set(KeyValue::new("http.method", "GET"));
            timer.set(KeyValue::new("http.method", "POST"));
        }

        assert_metrics_snapshot!(ctx, @r"
        - name: test.duration
          data:
            type: Histogram
            data_points:
              - attributes:
                  http.method: POST
                count: 1
                sum: 1.5
                min: 1.5
                max: 1.5
                bounds:
                  - 0
                  - 5
                  - 10
                  - 25
                  - 50
                  - 75
                  - 100
                  - 250
                  - 500
                  - 750
                  - 1000
                  - 2500
                  - 5000
                  - 7500
                  - 10000
                bucket_counts:
                  - 0
                  - 1
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
                  - 0
            temporality: Cumulative
        ");
    }
}
