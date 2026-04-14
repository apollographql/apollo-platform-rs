use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::metrics::Clock;
use apollo_opentelemetry::metrics::HistogramExt;
use apollo_opentelemetry::metrics::RecordDurationGuard;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::ObservableUpDownCounter;
use opentelemetry_semantic_conventions::attribute;
use opentelemetry_semantic_conventions::metric;
use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;

/// A [RecordDurationGuard] wrapper that records an `error.type = aborted` attribute on drop, unless
/// `.finish()` is called.
#[must_use = "Must call .finish() when the measured operation is complete"]
pub(crate) struct CancellableDurationGuard {
    inner: RecordDurationGuard,
    completed: bool,
}

impl CancellableDurationGuard {
    pub(crate) fn new(inner: RecordDurationGuard) -> Self {
        Self {
            inner,
            completed: false,
        }
    }

    pub(crate) fn finish(mut self) {
        self.completed = true;
    }
}

impl Deref for CancellableDurationGuard {
    type Target = RecordDurationGuard;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for CancellableDurationGuard {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl Drop for CancellableDurationGuard {
    fn drop(&mut self) {
        if !self.completed {
            self.inner
                .set(KeyValue::new(attribute::ERROR_TYPE, "aborted"));
        }
    }
}

/// Contains OTel instruments and attributes for database clients.
///
/// Where possible, use the methods to record values, as these will automatically report pool
/// attributes; where not possible, make sure you include the `attributes` from this struct.
///
/// Instruments should be stored in this structure if at all possible, to make sure they're tied to
/// the lifetime of the pool and not eg. to individual connections.
#[derive(Debug)]
pub(crate) struct Metrics {
    pub(crate) attributes: Arc<[KeyValue]>,

    pub(crate) db_client_connection_timeouts: Counter<u64>,
    pub(crate) db_client_connection_create_time: Histogram<f64>,
    pub(crate) db_client_connection_wait_time: Histogram<f64>,
    pub(crate) db_client_connection_use_time: Histogram<f64>,
    pub(crate) db_client_operation_duration: Histogram<f64>,
}

impl Metrics {
    pub(crate) fn new(attributes: Arc<[KeyValue]>) -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        Self {
            attributes,

            db_client_connection_timeouts: meter
                .u64_counter(metric::DB_CLIENT_CONNECTION_TIMEOUTS)
                .with_description(
                    "The number of connection timeouts that have occurred trying to obtain a connection from the pool"
                )
                .with_unit("{timeout}")
                .build(),
            db_client_connection_create_time: meter
                .f64_histogram(metric::DB_CLIENT_CONNECTION_CREATE_TIME)
                .with_description("The time it took to create a new connection")
                .with_unit("s")
                .with_boundaries(vec![0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0])
                .build(),
            db_client_connection_wait_time: meter
                .f64_histogram(metric::DB_CLIENT_CONNECTION_WAIT_TIME)
                .with_description("The time it took to obtain an open connection from the pool")
                .with_unit("s")
                .with_boundaries(vec![0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0])
                .build(),
            db_client_connection_use_time: meter
                .f64_histogram(metric::DB_CLIENT_CONNECTION_USE_TIME)
                .with_description(
                    "The time between borrowing a connection and returning it to the pool",
                )
                .with_unit("s")
                .with_boundaries(vec![0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0])
                .build(),
            db_client_operation_duration: meter
                .f64_histogram(metric::DB_CLIENT_OPERATION_DURATION)
                .with_description(
                    "Command duration from the application's point of view (includes retries)",
                )
                .with_unit("s")
                .with_boundaries(vec![0.001, 0.005, 0.01, 0.05, 0.1, 0.5, 1.0, 5.0, 10.0])
                .build(),
        }
    }

    /// Start recording pool config and statistics metrics.
    pub(crate) fn pool_metrics<M>(&self, pool: bb8::Pool<M>) -> Arc<PoolMetricsGuard>
    where
        M: bb8::ManageConnection,
    {
        Arc::new(PoolMetricsGuard::new(pool, self.attributes.clone()))
    }

    pub(crate) fn record_connection_timeout(&self) {
        self.db_client_connection_timeouts.add(1, &self.attributes);
    }

    pub(crate) fn record_connection_wait_time_on_drop(&self, clock: Clock) -> RecordDurationGuard {
        self.db_client_connection_wait_time
            .clone()
            .record_duration_on_drop_with_clock(clock, &self.attributes[..])
    }

    pub(crate) fn record_connection_create_time_on_drop(
        &self,
        clock: Clock,
    ) -> RecordDurationGuard {
        self.db_client_connection_create_time
            .clone()
            .record_duration_on_drop_with_clock(clock, &self.attributes[..])
    }

    pub(crate) fn record_connection_use_time_on_drop(&self, clock: Clock) -> RecordDurationGuard {
        self.db_client_connection_use_time
            .clone()
            .record_duration_on_drop_with_clock(clock, &self.attributes[..])
    }

    pub(crate) fn record_operation_duration_on_drop(
        &self,
        clock: Clock,
    ) -> CancellableDurationGuard {
        CancellableDurationGuard::new(
            self.db_client_operation_duration
                .clone()
                .record_duration_on_drop_with_clock(clock, &self.attributes[..]),
        )
    }
}

/// Contains gauges for bb8 pool metrics.
#[derive(Debug)]
pub(crate) struct PoolMetricsGuard {
    _db_client_connection_count: ObservableUpDownCounter<i64>,
    _db_client_connection_idle_max: ObservableUpDownCounter<i64>,
    _db_client_connection_idle_min: ObservableUpDownCounter<i64>,
    _db_client_connection_max: ObservableUpDownCounter<i64>,
    _db_client_connection_pending_requests: ObservableUpDownCounter<i64>,
}

impl PoolMetricsGuard {
    pub(crate) fn new<M>(pool: bb8::Pool<M>, attributes: Arc<[KeyValue]>) -> Self
    where
        M: bb8::ManageConnection,
    {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        let mut used_attrs = attributes.to_vec();
        used_attrs.push(KeyValue::new(attribute::DB_CLIENT_CONNECTION_STATE, "used"));

        let mut idle_attrs = attributes.to_vec();
        idle_attrs.push(KeyValue::new(attribute::DB_CLIENT_CONNECTION_STATE, "idle"));

        Self {
            _db_client_connection_count: meter
                .i64_observable_up_down_counter(metric::DB_CLIENT_CONNECTION_COUNT)
                .with_description("Current connections by state")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    move |instrument| {
                        let bb8::State {
                            connections,
                            idle_connections,
                            ..
                        } = pool.state();

                        let used_connections = i64::from(connections - idle_connections);
                        instrument.observe(used_connections, &used_attrs);

                        let idle_connections = i64::from(idle_connections);
                        instrument.observe(idle_connections, &idle_attrs);
                    }
                })
                .build(),
            _db_client_connection_idle_max: meter
                .i64_observable_up_down_counter(metric::DB_CLIENT_CONNECTION_IDLE_MAX)
                .with_description("The maximum number of idle open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let attributes = attributes.clone();
                    move |instrument| {
                        let max_idle = i64::from(pool.config().max_size);
                        instrument.observe(max_idle, &attributes);
                    }
                })
                .build(),
            _db_client_connection_idle_min: meter
                .i64_observable_up_down_counter(metric::DB_CLIENT_CONNECTION_IDLE_MIN)
                .with_description("The minimum number of idle open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let attributes = attributes.clone();
                    move |instrument| {
                        let min_idle = i64::from(pool.config().min_idle.unwrap_or(0));
                        instrument.observe(min_idle, &attributes);
                    }
                })
                .build(),
            _db_client_connection_max: meter
                .i64_observable_up_down_counter(metric::DB_CLIENT_CONNECTION_MAX)
                .with_description("The maximum number of open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let attributes = attributes.clone();
                    move |instrument| {
                        let max = i64::from(pool.config().max_size);
                        instrument.observe(max, &attributes);
                    }
                })
                .build(),
            _db_client_connection_pending_requests: meter
                .i64_observable_up_down_counter(metric::DB_CLIENT_CONNECTION_PENDING_REQUESTS)
                .with_description("Current pending requests for an open connection")
                .with_unit("{request}")
                .with_callback({
                    let pool = pool.clone();
                    move |instrument| {
                        let pending_requests = pool.state().statistics.pending_gets() as i64;
                        instrument.observe(pending_requests, &attributes);
                    }
                })
                .build(),
        }
    }
}
