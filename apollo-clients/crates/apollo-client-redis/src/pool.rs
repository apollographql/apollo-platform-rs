use crate::semconv::OperationMetrics;
use crate::semconv::WithOperationTelemetry;
use apollo_opentelemetry::default_instrumentation_scope;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::ObservableGauge;
use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;
use std::time::Instant;

pub type PooledConnection<'a, M> = WithUseTime<bb8::PooledConnection<'a, M>>;

/// A wrapper for [bb8] pools that emits connection pool metrics according to OTel semantic
/// conventions.
#[derive(Clone)]
pub struct Pool<M>
where
    M: bb8::ManageConnection,
{
    pool: bb8::Pool<M>,
    metrics: Arc<PoolMetrics>,
    connection_metrics: Arc<ConnectionMetrics>,
}

impl<M> Pool<M>
where
    M: bb8::ManageConnection,
{
    pub fn new(pool: bb8::Pool<M>, name: &str, base_attrs: Vec<KeyValue>) -> Self {
        let metrics = PoolMetrics::new(pool.clone(), name);
        // TODO(@goto-bus-stop): don't create multiple of these
        let connection_metrics = ConnectionMetrics::new();

        // XXX(@goto-bus-stop): Use later
        _ = base_attrs;

        Self {
            pool,
            metrics: Arc::new(metrics),
            connection_metrics: Arc::new(connection_metrics),
        }
    }
}

impl<M> Pool<M>
where
    M: bb8::ManageConnection,
{
    fn emit_err_metrics(&self, err: &bb8::RunError<M::Error>) {
        if let bb8::RunError::TimedOut = err {
            self.metrics
                .db_client_connection_timeouts
                .add(1, &self.metrics.name_attrs);
        }
    }

    /// Obtain a connection from the pool, with telemetry. See [bb8::Pool::get].
    pub async fn get(&self) -> Result<PooledConnection<'_, M>, bb8::RunError<M::Error>> {
        self.pool
            .get()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| WithUseTime::new(conn, self.connection_metrics.clone()))
    }

    /// Obtain a connection from the pool, with telemetry. See [bb8::Pool::get_owned].
    pub async fn get_owned(&self) -> Result<PooledConnection<'static, M>, bb8::RunError<M::Error>> {
        self.pool
            .get_owned()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| WithUseTime::new(conn, self.connection_metrics.clone()))
    }

    /// Create a new, *unpooled* connection, with telemetry. See [bb8::Pool::dedicated_connection].
    pub async fn dedicated_connection(&self) -> Result<M::Connection, M::Error> {
        self.pool.dedicated_connection().await
    }

    /// Add a connection to the pool, with telemetry. See [bb8::Pool::add].
    fn add(&self, conn: M::Connection) -> Result<(), bb8::AddError<M::Connection>> {
        self.pool.add(conn)
    }
}

/// Provide access to other Pool methods.
impl<M> Deref for Pool<M>
where
    M: bb8::ManageConnection,
{
    type Target = bb8::Pool<M>;

    fn deref(&self) -> &Self::Target {
        &self.pool
    }
}

#[derive(Debug)]
pub(crate) struct PoolMetrics {
    name_attrs: Arc<[KeyValue]>,
    _db_client_connection_count: ObservableGauge<u64>,
    _db_client_connection_idle_max: ObservableGauge<u64>,
    _db_client_connection_idle_min: ObservableGauge<u64>,
    _db_client_connection_max: ObservableGauge<u64>,
    _db_client_connection_pending_requests: ObservableGauge<u64>,
    // TODO(@goto-bus-stop): implementing this requires wrapping Pool
    db_client_connection_timeouts: Counter<u64>,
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
            name_attrs: name_attrs.clone(),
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
            db_client_connection_timeouts: meter
                .u64_counter("db.client.connection.timeouts")
                .with_description(
                    "The number of connection timeouts that have occurred trying to obtain a connection from the pool"
                )
                .with_unit("{timeout}")
                .build(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ConnectionMetrics {
    db_client_connection_create_time: Histogram<f64>,
    // TODO(@goto-bus-stop): implementing this requires wrapping Pool
    _db_client_connection_wait_time: Histogram<f64>,
    // TODO(@goto-bus-stop): this should be part of WithOperationTelemetry<T>
    db_client_connection_use_time: Histogram<f64>,
}

impl ConnectionMetrics {
    pub(crate) fn new() -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        Self {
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
            db_client_connection_use_time: meter
                .f64_histogram("db.client.connection.use_time")
                .with_description(
                    "The time between borrowing a connection and returning it to the pool",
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

/// A wrapper for database pool connections that adds telemetry according to OTel semantic conventions.
#[derive(Clone, Debug)]
pub struct WithUseTime<T> {
    inner: T,
    metrics: Arc<ConnectionMetrics>,
    // TODO(@goto-bus-stop): testable clock abstraction
    acquired_at: Instant,
}

impl<T> WithUseTime<T> {
    fn new(inner: T, metrics: Arc<ConnectionMetrics>) -> Self {
        Self {
            inner,
            metrics,
            acquired_at: Instant::now(),
        }
    }
}

impl<T> Drop for WithUseTime<T> {
    fn drop(&mut self) {
        let duration = self.acquired_at.elapsed().as_secs_f64();
        // TODO(@goto-bus-stop): pool name attribute (need to create all the metrics things first
        // thing)
        self.metrics
            .db_client_connection_use_time
            .record(duration, &[]);
    }
}

impl<T> Deref for WithUseTime<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T> DerefMut for WithUseTime<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metric;
    use apollo_opentelemetry_test::assert_metrics_snapshot;
    use opentelemetry_semantic_conventions::attribute;

    struct MockConnection;

    /// A noop connection manager that immediately returns a mock connection object.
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

    /// A noop connection manager that waits the specified amount of time before returning a mock
    /// connection object.
    struct DelayNoopManager(Duration);
    impl bb8::ManageConnection for DelayNoopManager {
        type Connection = MockConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            tokio::time::sleep(self.0).await;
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

    #[tokio::test]
    async fn db_client_connection_pool_timeout_metrics() {
        let cx = TelemetryContext::new();

        let pool = Pool::new(
            bb8::Pool::builder()
                .connection_timeout(Duration::from_millis(1))
                .build(DelayNoopManager(Duration::from_millis(20)))
                .await
                .unwrap(),
            "test_pool",
            vec![],
        );

        match pool.get().await {
            Err(bb8::RunError::TimedOut) => {}
            _ => unreachable!("expected a TimedOut error"),
        }

        // TODO(@goto-bus-stop): assert value = 1
        assert_metric!(
            cx,
            "db.client.connection.timeouts",
            "db.client.connection.pool.name" = "test_pool",
        );

        match pool.get_owned().await {
            Err(bb8::RunError::TimedOut) => {}
            _ => unreachable!("expected a TimedOut error"),
        }

        // TODO(@goto-bus-stop): assert value = 2
        assert_metric!(
            cx,
            "db.client.connection.timeouts",
            "db.client.connection.pool.name" = "test_pool",
        );
    }
}
