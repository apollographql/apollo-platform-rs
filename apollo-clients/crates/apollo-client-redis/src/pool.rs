//! Implements OTel semantic conventions + Redis client extensions for connection pools.
//!
//! Reference:
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-metrics/>
//! - <https://redis.io/docs/latest/develop/clients/observability/>

use crate::connection::WithOperationTelemetry;
use crate::metrics::Metrics;
use crate::metrics::PoolMetricsGuard;
use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;
use std::time::Instant;

pub(crate) type PooledConnection<'a, M> = WithUseTime<bb8::PooledConnection<'a, M>>;

/// A wrapper for a [`bb8::Pool`] that emits connection pool metrics according to OTel semantic
/// conventions.
#[derive(Clone)]
pub(crate) struct Pool<M>
where
    M: bb8::ManageConnection,
{
    pool: bb8::Pool<M>,
    metrics: Arc<Metrics>,
    _pool_metrics: Arc<PoolMetricsGuard>,
}

impl<M> Pool<M>
where
    M: bb8::ManageConnection,
{
    pub(crate) fn new(pool: bb8::Pool<M>, metrics: Arc<Metrics>) -> Self {
        let pool_metrics = metrics.pool_metrics(pool.clone());

        Self {
            pool,
            metrics,
            _pool_metrics: pool_metrics,
        }
    }
}

impl<M> Pool<M>
where
    M: bb8::ManageConnection,
{
    fn emit_err_metrics(&self, err: &bb8::RunError<M::Error>) {
        if let bb8::RunError::TimedOut = err {
            self.metrics.record_connection_timeout();
        }
    }

    /// Obtain a connection from the pool, with telemetry. See [bb8::Pool::get].
    pub(crate) async fn get(&self) -> Result<PooledConnection<'_, M>, bb8::RunError<M::Error>> {
        self.pool
            .get()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| WithUseTime::new(conn, self.metrics.clone()))
    }

    /// Obtain a connection from the pool, with telemetry. See [bb8::Pool::get_owned].
    pub(crate) async fn get_owned(
        &self,
    ) -> Result<PooledConnection<'static, M>, bb8::RunError<M::Error>> {
        self.pool
            .get_owned()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| WithUseTime::new(conn, self.metrics.clone()))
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

/// A wrapper for using [`redis`] clients with [`bb8`] that adds telemetry according to OTel semantic conventions.
#[derive(Clone, Debug)]
pub struct WithConnectionTelemetry<P> {
    inner: P,
    metrics: Arc<Metrics>,
}

impl<P> WithConnectionTelemetry<P> {
    pub(crate) fn new(inner: P, metrics: Arc<Metrics>) -> Self {
        Self { inner, metrics }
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
        let result = self
            .inner
            .connect()
            .await
            .map(|connection| WithOperationTelemetry::new(connection, self.metrics.clone()));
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
    metrics: Arc<Metrics>,
    // TODO(@goto-bus-stop): testable clock abstraction
    acquired_at: Instant,
}

impl<T> WithUseTime<T> {
    fn new(inner: T, metrics: Arc<Metrics>) -> Self {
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
        self.metrics.record_connection_use_time(duration);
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
    use opentelemetry::KeyValue;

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

        let metrics =
            Metrics::new(vec![KeyValue::new("db.client.connection.pool.name", "test_pool")].into());

        let _pool = Pool::new(
            bb8::Pool::builder()
                .max_size(10)
                .min_idle(2)
                .build(NoopManager)
                .await
                .unwrap(),
            Arc::new(metrics),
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

        let metrics = Arc::new(Metrics::new(
            vec![KeyValue::new("db.client.connection.pool.name", "test_pool")].into(),
        ));

        let pool = Pool::new(
            bb8::Pool::builder()
                .connection_timeout(Duration::from_millis(1))
                .build(DelayNoopManager(Duration::from_millis(20)))
                .await
                .unwrap(),
            metrics,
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
