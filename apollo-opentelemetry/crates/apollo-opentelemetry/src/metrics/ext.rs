use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Histogram, UpDownCounter};

use super::{ActiveGuard, AddValueGuard, Clock, RecordDurationGuard, RecordValueGuard};

/// Extension methods on [`Histogram<T>`] for creating RAII recording guards.
///
/// Import this trait to use [`record_on_drop`](HistogramExt::record_on_drop) and
/// [`record_duration_on_drop`](HistogramExt::record_duration_on_drop) directly on histogram instruments.
pub trait HistogramExt<T> {
    /// Records `value` on drop. The value can be updated via [`RecordValueGuard::value`]
    /// or suppressed via [`RecordValueGuard::cancel`].
    fn record_on_drop<const N: usize>(
        self,
        value: T,
        attributes: [KeyValue; N],
    ) -> RecordValueGuard<T>;

    /// Records elapsed time in seconds on drop. Attributes can be added via
    /// [`RecordDurationGuard::set`]; recording can be suppressed via [`RecordDurationGuard::cancel`].
    fn record_duration_on_drop<const N: usize>(
        self,
        attributes: [KeyValue; N],
    ) -> RecordDurationGuard
    where
        Histogram<T>: Into<Histogram<f64>>;

    /// Records elapsed time in seconds on drop using a custom clock. Useful for testing.
    fn record_duration_on_drop_with_clock<C: Clock, const N: usize>(
        self,
        clock: C,
        attributes: [KeyValue; N],
    ) -> RecordDurationGuard<C>
    where
        Histogram<T>: Into<Histogram<f64>>;
}

impl<T> HistogramExt<T> for Histogram<T> {
    fn record_on_drop<const N: usize>(
        self,
        value: T,
        attributes: [KeyValue; N],
    ) -> RecordValueGuard<T> {
        RecordValueGuard::new(self, value, attributes)
    }

    fn record_duration_on_drop<const N: usize>(
        self,
        attributes: [KeyValue; N],
    ) -> RecordDurationGuard
    where
        Histogram<T>: Into<Histogram<f64>>,
    {
        RecordDurationGuard::new(self.into(), attributes)
    }

    fn record_duration_on_drop_with_clock<C: Clock, const N: usize>(
        self,
        clock: C,
        attributes: [KeyValue; N],
    ) -> RecordDurationGuard<C>
    where
        Histogram<T>: Into<Histogram<f64>>,
    {
        RecordDurationGuard::with_clock(self.into(), clock, attributes)
    }
}

/// Extension methods on [`Counter<T>`] for creating RAII counter guards.
///
/// Import this trait to use [`add_on_drop`](CounterExt::add_on_drop) directly on counter instruments.
pub trait CounterExt<T> {
    /// Adds `value` to the counter on drop. The value can be updated via [`AddValueGuard::value`],
    /// attributes can be added or updated via [`AddValueGuard::set`], and recording can be
    /// suppressed via [`AddValueGuard::cancel`].
    fn add_on_drop<const N: usize>(self, value: T, attributes: [KeyValue; N]) -> AddValueGuard<T>;
}

impl<T> CounterExt<T> for Counter<T> {
    fn add_on_drop<const N: usize>(self, value: T, attributes: [KeyValue; N]) -> AddValueGuard<T> {
        AddValueGuard::new(self, value, attributes)
    }
}

/// Extension methods on [`UpDownCounter<T>`] for creating RAII active guards.
///
/// Import this trait to use [`add_active`](UpDownCounterExt::add_active) directly on up-down counter instruments.
pub trait UpDownCounterExt<T: From<i8>> {
    /// Increments the counter immediately and decrements it on drop.
    fn add_active<const N: usize>(self, attributes: [KeyValue; N]) -> ActiveGuard<T, N>;
}

impl<T: From<i8>> UpDownCounterExt<T> for UpDownCounter<T> {
    fn add_active<const N: usize>(self, attributes: [KeyValue; N]) -> ActiveGuard<T, N> {
        ActiveGuard::new(self, attributes)
    }
}
