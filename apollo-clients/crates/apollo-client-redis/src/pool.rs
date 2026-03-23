use crate::semconv::OperationMetrics;
use crate::semconv::WithOperationTelemetry;
use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::ObservableGauge;
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
pub struct Pool<M>
where
    M: bb8::ManageConnection,
{
    pool: bb8::Pool<M>,
    metrics: Arc<PoolMetrics>,
}

impl<M> Pool<M>
where
    M: bb8::ManageConnection,
{
    pub fn new(pool: bb8::Pool<M>, name: &str, base_attrs: Vec<KeyValue>) -> Self {
        let metrics = PoolMetrics::new(pool.clone(), name);

        // XXX(@goto-bus-stop): Use later
        _ = base_attrs;

        Self {
            pool,
            metrics: Arc::new(metrics),
        }
    }
}

#[derive(Debug)]
pub(crate) struct PoolMetrics {
    _db_client_connection_count: ObservableGauge<u64>,
    _db_client_connection_idle_max: ObservableGauge<u64>,
    _db_client_connection_idle_min: ObservableGauge<u64>,
    _db_client_connection_max: ObservableGauge<u64>,
    _db_client_connection_pending_requests: ObservableGauge<u64>,
}

impl PoolMetrics {
    pub(crate) fn new<M>(pool: bb8::Pool<M>, name: &str) -> Self
    where
        M: bb8::ManageConnection,
    {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        // Pool name is included in *all* metrics, even the pool config metrics that do not have
        // the base attributes.
        let name = Arc::<str>::from(name);
        let name_attrs: Arc<[KeyValue]> = Arc::new([KeyValue::new(
            "db.client.connection.pool.name",
            name.clone(),
        )]);

        let mut live_attrs = name_attrs.to_vec();
        live_attrs.push(KeyValue::new("db.client.connection.state", "live"));

        let mut idle_attrs = name_attrs.to_vec();
        idle_attrs.push(KeyValue::new("db.client.connection.state", "idle"));

        Self {
            _db_client_connection_count: meter
                .u64_observable_gauge("db.client.connection.count")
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

                        let live_connections = u64::from(connections - idle_connections);
                        instrument.observe(live_connections, &live_attrs);

                        let idle_connections = u64::from(idle_connections);
                        instrument.observe(idle_connections, &idle_attrs);
                    }
                })
                .build(),
            _db_client_connection_idle_max: meter
                .u64_observable_gauge("db.client.connection.idle.max")
                .with_description("The maximum number of idle open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let name_attrs = name_attrs.clone();
                    move |instrument| {
                        let max_idle = u64::from(pool.config().max_size);
                        instrument.observe(max_idle, &name_attrs);
                    }
                })
                .build(),
            _db_client_connection_idle_min: meter
                .u64_observable_gauge("db.client.connection.idle.min")
                .with_description("The minimum number of idle open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let name_attrs = name_attrs.clone();
                    move |instrument| {
                        let min_idle = u64::from(pool.config().min_idle.unwrap_or(0));
                        instrument.observe(min_idle, &name_attrs);
                    }
                })
                .build(),
            _db_client_connection_max: meter
                .u64_observable_gauge("db.client.connection.max")
                .with_description("The maximum number of open connections allowed")
                .with_unit("{connection}")
                .with_callback({
                    let pool = pool.clone();
                    let name_attrs = name_attrs.clone();
                    move |instrument| {
                        let max = u64::from(pool.config().max_size);
                        instrument.observe(max, &name_attrs);
                    }
                })
                .build(),
            _db_client_connection_pending_requests: meter
                .u64_observable_gauge("db.client.connection.pending_requests")
                .with_description("Current pending requests for an open connection")
                .with_unit("{request}")
                .with_callback({
                    let pool = pool.clone();
                    move |instrument| {
                        let pending_requests = pool.state().statistics.pending_gets();
                        instrument.observe(pending_requests, &name_attrs);
                    }
                })
                .build(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ConnectionMetrics {
    // TODO(@goto-bus-stop): implementing this requires wrapping Pool
    _db_client_connection_timeouts: Counter<u64>,
    db_client_connection_create_time: Histogram<f64>,
    // TODO(@goto-bus-stop): implementing this requires wrapping Pool
    _db_client_connection_wait_time: Histogram<f64>,
    // TODO(@goto-bus-stop): this should be part of WithOperationTelemetry<T>
    _db_client_connection_use_time: Histogram<f64>,
}

impl ConnectionMetrics {
    fn new() -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        Self {
            _db_client_connection_timeouts: meter
                .u64_counter("db.client.connection.timeouts")
                .with_description(
                    "The number of connection timeouts that have occurred trying to obtain a connection from the pool"
                )
                .with_unit("{timeout}")
                .build(),
            db_client_connection_create_time: meter
                .f64_histogram("db.client.connection.create_time")
                .with_description("The time it took to create a new connection")
                .with_unit("s")
                .build(),
            _db_client_connection_wait_time: meter
                .f64_histogram("db.client.connection.wait_time")
                .with_description("The time it took to obtain an open connection from the pool")
                .with_unit("s")
                .build(),
            _db_client_connection_use_time: meter
                .f64_histogram("db.client.connection.use_time")
                .with_description(
                    "The time between borrowing a connection and returning it to the pool"
                )
                .with_unit("s")
                .build(),
        }
    }
}

/// A wrapper for redis pools that adds telemetry according to OTel semantic conventions.
#[derive(Clone, Debug)]
pub struct WithConnectionTelemetry<P> {
    inner: P,
    metrics: Arc<ConnectionMetrics>,
    operation_metrics: Arc<OperationMetrics>,
}

impl<P> WithConnectionTelemetry<P> {
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            metrics: Arc::new(ConnectionMetrics::new()),
            operation_metrics: Arc::new(OperationMetrics::new()),
        }
    }
}

impl<P> bb8::ManageConnection for WithConnectionTelemetry<P>
where
    P: bb8::ManageConnection,
{
    type Connection = WithOperationTelemetry<P::Connection>;
    type Error = P::Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        let start = Instant::now();
        let result = self.inner.connect().await.map(|connection| {
            WithOperationTelemetry::new(connection, self.operation_metrics.clone())
        });
        let duration = start.elapsed().as_secs_f64();

        self.metrics
            .db_client_connection_create_time
            .record(duration, &[]);

        result
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        self.inner.is_valid(conn).await
    }

    fn has_broken(&self, conn: &mut Self::Connection) -> bool {
        self.inner.has_broken(conn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metrics_snapshot;
    use opentelemetry_semantic_conventions::attribute;

    struct MockConnection;

    struct NoopManager;
    impl bb8::ManageConnection for NoopManager {
        type Connection = MockConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            Ok(MockConnection)
        }

        async fn is_valid(&self, _conn: &mut Self::Connection) -> Result<(), Self::Error> {
            Ok(())
        }

        fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
            false
        }
    }

    #[tokio::test]
    async fn db_client_connection_pool_metrics() {
        let cx = TelemetryContext::new();

        let _pool = Pool::new(
            bb8::Pool::builder()
                .max_size(10)
                .min_idle(2)
                .build(NoopManager)
                .await
                .unwrap(),
            "test_pool",
            // Passing this in to verify that it's *not* part of the pool metrics
            vec![KeyValue::new(attribute::DB_SYSTEM_NAME, "redis")],
        );

        // Of particular attention: `connection.state=idle` must report 2
        assert_metrics_snapshot!(cx, @r#"
        - name: db.client.connection.count
          description: Current connections by state
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                  db.client.connection.state: idle
                value: 2
              - attributes:
                  db.client.connection.pool.name: test_pool
                  db.client.connection.state: live
                value: 0
        - name: db.client.connection.idle.max
          description: The maximum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 10
        - name: db.client.connection.idle.min
          description: The minimum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 2
        - name: db.client.connection.max
          description: The maximum number of open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 10
        - name: db.client.connection.pending_requests
          description: Current pending requests for an open connection
          unit: "{request}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 0
        "#);
    }
}
