use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::HistogramExt as _;
use apollo_opentelemetry::metrics::RecordDurationGuard;
use apollo_opentelemetry::metrics::TrackGuard;
use apollo_opentelemetry::metrics::UpDownCounterExt as _;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::UpDownCounter;

const COPY_COUNT: &str = "apollo.service_pool.copy.count";
const ACQUIRE_DURATION: &str = "apollo.service_pool.acquire.duration";
const DROPPED: &str = "apollo.service_pool.copy.dropped";

const ATTR_NAME: &str = "apollo.service_pool.name";
const ATTR_STATE: &str = "apollo.service_pool.copy.state";
const ATTR_PHASE: &str = "apollo.service_pool.acquire.phase";
const ATTR_DROP_REASON: &str = "apollo.service_pool.copy.drop_reason";

/// Why a copy was discarded instead of returned to the pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropReason {
    /// The pool already held its maximum number of idle copies.
    Full,
    /// The handle holding the copy was dropped before calling it.
    Abandoned,
    /// The copy's `poll_ready` returned an error.
    Failed,
}

/// One pool's instruments, with its attribute sets built once rather than on every recording.
pub(crate) struct Instruments {
    copy_count: UpDownCounter<i64>,
    acquire_duration: Histogram<f64>,
    dropped: Counter<u64>,
    idle_state: KeyValue,
    in_use_state: KeyValue,
    in_use_attributes: [KeyValue; 2],
    create: [KeyValue; 2],
    ready: [KeyValue; 2],
    full: [KeyValue; 2],
    abandoned: [KeyValue; 2],
    failed: [KeyValue; 2],
}

impl Instruments {
    pub(crate) fn new(name: &'static str) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());
        let copy_count = meter
            .i64_up_down_counter(COPY_COUNT)
            .with_description(
                "Number of copies of the pooled service, idle in the pool or held by a request \
                 that has not yet been sent to it.",
            )
            .with_unit("{copy}")
            .build();
        let acquire_duration = meter
            .f64_histogram(ACQUIRE_DURATION)
            .with_description(
                "Time a request spent getting its copy of the pooled service: `create` while a \
                 new copy was made because none was idle, `ready` while waiting for the copy to \
                 become ready.",
            )
            .with_unit("s")
            .build();
        let dropped = meter
            .u64_counter(DROPPED)
            .with_description("Number of copies discarded instead of returned to the pool.")
            .with_unit("{copy}")
            .build();

        let with_name = |key: &'static str, value: &'static str| {
            [KeyValue::new(ATTR_NAME, name), KeyValue::new(key, value)]
        };
        let in_use_attributes = with_name(ATTR_STATE, "in_use");
        // Report both states from the start, so a pool that has never lent a copy shows zero
        // rather than no series at all.
        copy_count.add(0, &with_name(ATTR_STATE, "idle"));
        copy_count.add(0, &in_use_attributes);
        Self {
            idle_state: KeyValue::new(ATTR_STATE, "idle"),
            in_use_state: KeyValue::new(ATTR_STATE, "in_use"),
            in_use_attributes,
            create: with_name(ATTR_PHASE, "create"),
            ready: with_name(ATTR_PHASE, "ready"),
            full: with_name(ATTR_DROP_REASON, "full"),
            abandoned: with_name(ATTR_DROP_REASON, "abandoned"),
            failed: with_name(ATTR_DROP_REASON, "failed"),
            copy_count,
            acquire_duration,
            dropped,
        }
    }

    /// Counts a new copy as in use until the guard is dropped.
    pub(crate) fn track_copy(&self) -> TrackGuard<i64> {
        self.copy_count.track(self.in_use_attributes.clone())
    }

    pub(crate) fn set_idle(&self, copy: &mut TrackGuard<i64>) {
        copy.set(self.idle_state.clone());
    }

    pub(crate) fn set_in_use(&self, copy: &mut TrackGuard<i64>) {
        copy.set(self.in_use_state.clone());
    }

    pub(crate) fn time_create(&self) -> RecordDurationGuard {
        self.acquire_duration
            .record_duration_on_drop(self.create.clone())
    }

    /// Times a lent copy's wait to become ready until the guard is dropped, whether or not the
    /// copy became ready.
    pub(crate) fn time_ready(&self) -> RecordDurationGuard {
        self.acquire_duration
            .record_duration_on_drop(self.ready.clone())
    }

    pub(crate) fn dropped(&self, reason: DropReason) {
        let attributes = match reason {
            DropReason::Full => &self.full,
            DropReason::Abandoned => &self.abandoned,
            DropReason::Failed => &self.failed,
        };
        self.dropped.add(1, attributes);
    }
}
