use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::HistogramExt as _;
use apollo_opentelemetry::metrics::RecordDurationGuard;
use apollo_opentelemetry::metrics::TrackGuard;
use apollo_opentelemetry::metrics::UpDownCounterExt as _;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::UpDownCounter;

const INSTANCE_COUNT: &str = "apollo.service_pool.instance.count";
const ACQUIRE_DURATION: &str = "apollo.service_pool.acquire.duration";
const DROPPED: &str = "apollo.service_pool.instance.dropped";

const ATTR_NAME: &str = "apollo.service_pool.name";
const ATTR_STATE: &str = "apollo.service_pool.instance.state";
const ATTR_PHASE: &str = "apollo.service_pool.acquire.phase";
const ATTR_DROP_REASON: &str = "apollo.service_pool.instance.drop_reason";

/// Why an instance was discarded instead of returned to the pool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DropReason {
    /// The pool already held its maximum number of idle instances.
    Full,
    /// The handle holding the instance was dropped before calling it.
    Abandoned,
    /// The instance's `poll_ready` returned an error.
    Failed,
}

/// One pool's instruments, with its attribute sets built once rather than on every recording.
pub(crate) struct Instruments {
    instance_count: UpDownCounter<i64>,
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
        let instance_count = meter
            .i64_up_down_counter(INSTANCE_COUNT)
            .with_description(
                "Number of instances of the pooled service, idle in the pool or held by a \
                 request that has not yet been sent to it.",
            )
            .with_unit("{instance}")
            .build();
        let acquire_duration = meter
            .f64_histogram(ACQUIRE_DURATION)
            .with_description(
                "Time a request spent getting its instance of the pooled service: `create` \
                 while a new instance was made because none was idle, `ready` while waiting for \
                 the instance to become ready.",
            )
            .with_unit("s")
            .build();
        let dropped = meter
            .u64_counter(DROPPED)
            .with_description("Number of instances discarded instead of returned to the pool.")
            .with_unit("{instance}")
            .build();

        let with_name = |key: &'static str, value: &'static str| {
            [KeyValue::new(ATTR_NAME, name), KeyValue::new(key, value)]
        };
        let in_use_attributes = with_name(ATTR_STATE, "in_use");
        // Report both states from the start, so a pool that has never lent an instance shows zero
        // rather than no series at all.
        instance_count.add(0, &with_name(ATTR_STATE, "idle"));
        instance_count.add(0, &in_use_attributes);
        Self {
            idle_state: KeyValue::new(ATTR_STATE, "idle"),
            in_use_state: KeyValue::new(ATTR_STATE, "in_use"),
            in_use_attributes,
            create: with_name(ATTR_PHASE, "create"),
            ready: with_name(ATTR_PHASE, "ready"),
            full: with_name(ATTR_DROP_REASON, "full"),
            abandoned: with_name(ATTR_DROP_REASON, "abandoned"),
            failed: with_name(ATTR_DROP_REASON, "failed"),
            instance_count,
            acquire_duration,
            dropped,
        }
    }

    /// Counts a new instance as in use until the guard is dropped.
    pub(crate) fn track_instance(&self) -> TrackGuard<i64> {
        self.instance_count.track(self.in_use_attributes.clone())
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

    /// Times a lent instance's wait to become ready until the guard is dropped, whether or not
    /// the instance became ready.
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
