//! Implements OTel semantic conventions + Redis client extensions for connection pools.
//!
//! Reference:
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-metrics/>

use apollo_opentelemetry::metrics::Clock;
use apollo_opentelemetry::metrics::RecordDurationGuard;
use opentelemetry::KeyValue;
use opentelemetry_semantic_conventions::attribute;

use crate::connection::WithOperationTelemetry;
use crate::metrics::Metrics;
use crate::metrics::PoolMetricsGuard;
use std::fmt::Debug;
use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;

/// A pooled connection instrumented with the `use_time` metric.
pub(crate) type PooledConnection<'a, M> =
    WithBorrowedConnectionTelemetry<bb8::PooledConnection<'a, M>>;

/// A wrapper for a [`bb8::Pool`] that emits connection pool metrics according to OTel semantic
/// conventions, including configuration metrics, connection count metrics, and connection
/// timeout metrics.
///
/// Connections obtained from the pool are instrumented with the `db.client.connection.use_time`
/// metric, and with metrics and spans when commands are issued on the connection.
#[derive(Clone)]
pub(crate) struct WithPoolTelemetry<M>
where
    M: bb8::ManageConnection,
{
    pool: bb8::Pool<M>,
    metrics: Arc<Metrics>,
    clock: Clock,
    _pool_metrics: Arc<PoolMetricsGuard>,
}

impl<M> WithPoolTelemetry<M>
where
    M: bb8::ManageConnection,
{
    pub(crate) fn new(pool: bb8::Pool<M>, metrics: Arc<Metrics>) -> Self {
        Self::with_clock(pool, metrics, Clock::new())
    }

    pub(crate) fn with_clock(pool: bb8::Pool<M>, metrics: Arc<Metrics>, clock: Clock) -> Self {
        let pool_metrics = metrics.pool_metrics(pool.clone());

        Self {
            pool,
            metrics,
            clock,
            _pool_metrics: pool_metrics,
        }
    }
}

impl<M> WithPoolTelemetry<M>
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
        let _guard = self
            .metrics
            .record_connection_wait_time_on_drop(self.clock.clone());

        self.pool
            .get()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| {
                WithBorrowedConnectionTelemetry::new(conn, self.metrics.clone(), self.clock.clone())
            })
    }

    /// Obtain a connection from the pool, with telemetry. See [bb8::Pool::get_owned].
    pub(crate) async fn get_owned(
        &self,
    ) -> Result<PooledConnection<'static, M>, bb8::RunError<M::Error>> {
        let _guard = self
            .metrics
            .record_connection_wait_time_on_drop(self.clock.clone());

        self.pool
            .get_owned()
            .await
            .inspect_err(|err| self.emit_err_metrics(err))
            .map(|conn| {
                WithBorrowedConnectionTelemetry::new(conn, self.metrics.clone(), self.clock.clone())
            })
    }
}

// Provide access to other Pool methods.
impl<M> Deref for WithPoolTelemetry<M>
where
    M: bb8::ManageConnection,
{
    type Target = bb8::Pool<M>;

    fn deref(&self) -> &Self::Target {
        &self.pool
    }
}

/// A wrapper for using [`redis`] clients that records the `db.client.connection.create_time` metric
/// when establishing a connection.
#[derive(Clone, Debug)]
pub struct WithConnectionCreateTelemetry<P> {
    inner: P,
    metrics: Arc<Metrics>,
    clock: Clock,
}

impl<P> WithConnectionCreateTelemetry<P> {
    pub(crate) fn new(inner: P, metrics: Arc<Metrics>) -> Self {
        Self::with_clock(inner, metrics, Clock::new())
    }

    pub(crate) fn with_clock(inner: P, metrics: Arc<Metrics>, clock: Clock) -> Self {
        Self {
            inner,
            metrics,
            clock,
        }
    }
}

/// Records `db.client.connection.create_time` on drop.
///
/// Adds `error.type = "Timeout"` unless [`success`](Self::success) is called first.
/// This ensures both explicit connection errors and future cancellation (e.g., by bb8's
/// connection timeout) are attributed correctly.
struct ConnectionCreateGuard {
    guard: RecordDurationGuard,
    succeeded: bool,
}

impl ConnectionCreateGuard {
    fn new(guard: RecordDurationGuard) -> Self {
        Self {
            guard,
            succeeded: false,
        }
    }

    fn success(mut self) {
        self.succeeded = true;
    }
}

impl Drop for ConnectionCreateGuard {
    fn drop(&mut self) {
        if !self.succeeded {
            self.guard
                .set(KeyValue::new(attribute::ERROR_TYPE, "Timeout"));
        }
    }
}

impl<P> bb8::ManageConnection for WithConnectionCreateTelemetry<P>
where
    P: bb8::ManageConnection,
{
    type Connection = P::Connection;
    type Error = P::Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        let guard = ConnectionCreateGuard::new(
            self.metrics
                .record_connection_create_time_on_drop(self.clock.clone()),
        );

        match self.inner.connect().await {
            Ok(conn) => {
                guard.success();
                Ok(conn)
            }
            Err(err) => Err(err),
        }
    }

    async fn is_valid(&self, conn: &mut Self::Connection) -> Result<(), Self::Error> {
        self.inner.is_valid(conn).await
    }

    fn has_broken(&self, conn: &mut Self::Connection) -> bool {
        self.inner.has_broken(conn)
    }
}

/// A wrapper for database pool connections that adds telemetry according to OTel semantic conventions.
///
/// When the connection is dropped, it is returned to the pool and the
/// `db.client.connection.use_time` metric is recorded.
pub struct WithBorrowedConnectionTelemetry<T> {
    inner: T,
    _duration_guard: RecordDurationGuard,
}

impl<T> Debug for WithBorrowedConnectionTelemetry<T>
where
    T: Debug,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WithBorrowedConnectionTelemetry")
            .field("inner", &self.inner)
            .finish_non_exhaustive()
    }
}

impl<T> WithBorrowedConnectionTelemetry<T> {
    fn new(inner: T, metrics: Arc<Metrics>, clock: Clock) -> Self {
        Self {
            inner,
            _duration_guard: metrics.record_connection_use_time_on_drop(clock),
        }
    }
}

impl<T> Deref for WithBorrowedConnectionTelemetry<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T> DerefMut for WithBorrowedConnectionTelemetry<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

// Implement ConnectionLike directly for pooled instrumented connections, so they can be used where
// an `impl ConnectionLike` is expected. Auto-deref doesn't play hard and fast enough to support
// `redis::cmd().exec_async(&mut connection)` otherwise.
impl<'c, M> redis::aio::ConnectionLike
    for WithBorrowedConnectionTelemetry<bb8::PooledConnection<'c, M>>
where
    M: bb8::ManageConnection,
    M::Connection: redis::aio::ConnectionLike,
{
    fn get_db(&self) -> i64 {
        self.inner.get_db()
    }

    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        self.inner.req_packed_command(cmd)
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        self.inner.req_packed_commands(pipeline, offset, count)
    }
}

/// Wrapper for connection pools that adds operation telemetry to connections returned by the pool.
#[derive(Clone, Debug)]
pub struct WithConnectionOperationTelemetry<P> {
    inner: P,
    metrics: Arc<Metrics>,
}

impl<P> WithConnectionOperationTelemetry<P> {
    pub(crate) fn new(inner: P, metrics: Arc<Metrics>) -> Self {
        Self { inner, metrics }
    }
}

impl<P> bb8::ManageConnection for WithConnectionOperationTelemetry<P>
where
    P: bb8::ManageConnection,
{
    type Connection = WithOperationTelemetry<P::Connection>;
    type Error = P::Error;

    async fn connect(&self) -> Result<Self::Connection, Self::Error> {
        self.inner
            .connect()
            .await
            .map(|connection| WithOperationTelemetry::new(connection, self.metrics.clone()))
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
    use std::time::Duration;

    use super::*;
    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metric;
    use apollo_opentelemetry_test::assert_metrics_snapshot;
    use opentelemetry::KeyValue;
    use opentelemetry_semantic_conventions::attribute;

    struct NoopConnection;
    impl redis::aio::ConnectionLike for NoopConnection {
        fn get_db(&self) -> i64 {
            0
        }

        fn req_packed_command<'a>(
            &'a mut self,
            _cmd: &'a redis::Cmd,
        ) -> redis::RedisFuture<'a, redis::Value> {
            Box::pin(std::future::ready(Ok(redis::Value::Nil)))
        }

        fn req_packed_commands<'a>(
            &'a mut self,
            _pipeline: &'a redis::Pipeline,
            _offset: usize,
            _count: usize,
        ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
            unimplemented!()
        }
    }

    /// A noop connection manager that immediately returns a mock connection object.
    struct NoopManager;
    impl bb8::ManageConnection for NoopManager {
        type Connection = NoopConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            Ok(NoopConnection)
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
        type Connection = NoopConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            tokio::time::sleep(self.0).await;
            Ok(NoopConnection)
        }

        async fn is_valid(&self, _conn: &mut Self::Connection) -> Result<(), Self::Error> {
            Ok(())
        }

        fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
            false
        }
    }

    /// A noop connection manager that advances a mock clock the specified amount of time before returning
    /// a mock connection object.
    struct MockDelayNoopManager(Arc<quanta::Mock>, Duration);
    impl bb8::ManageConnection for MockDelayNoopManager {
        type Connection = NoopConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            self.0.increment(self.1);
            Ok(NoopConnection)
        }

        async fn is_valid(&self, _conn: &mut Self::Connection) -> Result<(), Self::Error> {
            Ok(())
        }

        fn has_broken(&self, _conn: &mut Self::Connection) -> bool {
            false
        }
    }

    #[tokio::test]
    async fn can_call_exec_on_mut_with_use_time_pooled_reference() {
        let metrics = Metrics::new(
            vec![KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                "test_pool",
            )]
            .into(),
        );

        let pool = WithPoolTelemetry::new(
            bb8::Pool::builder().build_unchecked(NoopManager),
            Arc::new(metrics),
        );

        let mut conn = pool.get().await.expect("a connection");

        // Without the `ConnectionLike` impl for `WithBorrowedConnectionTelemetry<PooledConnection>`,
        // we would need to explicitly deref `conn` here.
        redis::cmd("PING")
            .exec_async(&mut conn)
            .await
            .expect("should respond");
    }

    #[tokio::test]
    async fn db_client_connection_pool_metrics() {
        let cx = TelemetryContext::new();

        let metrics = Metrics::new(
            vec![KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                "test_pool",
            )]
            .into(),
        );

        let _pool = WithPoolTelemetry::new(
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
            type: Sum
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                  db.client.connection.state: idle
                value: 2
              - attributes:
                  db.client.connection.pool.name: test_pool
                  db.client.connection.state: used
                value: 0
            is_monotonic: false
            temporality: Cumulative
        - name: db.client.connection.idle.max
          description: The maximum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Sum
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 10
            is_monotonic: false
            temporality: Cumulative
        - name: db.client.connection.idle.min
          description: The minimum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Sum
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 2
            is_monotonic: false
            temporality: Cumulative
        - name: db.client.connection.max
          description: The maximum number of open connections allowed
          unit: "{connection}"
          data:
            type: Sum
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 10
            is_monotonic: false
            temporality: Cumulative
        - name: db.client.connection.pending_requests
          description: Current pending requests for an open connection
          unit: "{request}"
          data:
            type: Sum
            data_points:
              - attributes:
                  db.client.connection.pool.name: test_pool
                value: 0
            is_monotonic: false
            temporality: Cumulative
        "#);
    }

    #[tokio::test]
    async fn db_client_connection_pool_timeout_metrics() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(
            vec![KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                "test_pool",
            )]
            .into(),
        ));

        let pool = WithPoolTelemetry::new(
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

        assert_metric!(
            cx,
            "db.client.connection.timeouts",
            value: 1,
            "db.client.connection.pool.name" = "test_pool",
        );

        match pool.get_owned().await {
            Err(bb8::RunError::TimedOut) => {}
            _ => unreachable!("expected a TimedOut error"),
        }

        assert_metric!(
            cx,
            "db.client.connection.timeouts",
            value: 2,
            "db.client.connection.pool.name" = "test_pool",
        );
    }

    #[tokio::test]
    async fn db_client_connection_pool_create_time_metric() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(
            vec![KeyValue::new("db.client.connection.pool.name", "test_pool")].into(),
        ));

        let (clock, mock) = Clock::mock();
        let manager = MockDelayNoopManager(mock, Duration::from_millis(161));
        let manager = WithConnectionCreateTelemetry::with_clock(manager, metrics.clone(), clock);

        let pool = bb8::Pool::builder().build_unchecked(manager);
        _ = pool.get().await.expect("should have a connection");

        assert_metric!(
            cx,
            "db.client.connection.create_time",
            count: 1,
            "db.client.connection.pool.name" = "test_pool",
        );
        assert_metric!(
            cx,
            "db.client.connection.create_time",
            sum: 0.161,
            "db.client.connection.pool.name" = "test_pool",
        );
    }

    #[tokio::test]
    async fn db_client_connection_pool_wait_time_metric() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(
            vec![KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                "test_pool",
            )]
            .into(),
        ));

        let (clock, mock) = Clock::mock();
        let pool = WithPoolTelemetry::with_clock(
            bb8::Pool::builder()
                .build_unchecked(MockDelayNoopManager(mock, Duration::from_millis(500))),
            metrics,
            clock,
        );

        // First time will be a new connection, recording 500ms wait time
        let connection = pool.get().await.expect("should have a connection");
        drop(connection);

        assert_metric!(
            cx,
            "db.client.connection.wait_time",
            count: 1,
            "db.client.connection.pool.name" = "test_pool",
        );
        assert_metric!(
            cx,
            "db.client.connection.wait_time",
            sum: 0.5,
            "db.client.connection.pool.name" = "test_pool",
        );

        // Second time will reuse the connection, recording 0ms wait time because the mock clock
        // doesn't advance
        let connection = pool.get().await.expect("should have a connection");
        drop(connection);

        assert_metric!(
            cx,
            "db.client.connection.wait_time",
            count: 2,
            "db.client.connection.pool.name" = "test_pool",
        );
        assert_metric!(
            cx,
            "db.client.connection.wait_time",
            sum: 0.5,
            "db.client.connection.pool.name" = "test_pool",
        );
    }

    #[tokio::test]
    async fn db_client_connection_pool_use_time_metric() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(
            vec![KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                "test_pool",
            )]
            .into(),
        ));

        let (clock, mock) = Clock::mock();
        let pool = WithPoolTelemetry::with_clock(
            bb8::Pool::builder().build_unchecked(NoopManager),
            metrics,
            clock,
        );

        let connection = pool.get().await.expect("should have a connection");
        mock.increment(Duration::from_millis(750));
        drop(connection);

        assert_metric!(
            cx,
            "db.client.connection.use_time",
            count: 1,
            "db.client.connection.pool.name" = "test_pool",
        );
        assert_metric!(
            cx,
            "db.client.connection.use_time",
            sum: 0.75,
            "db.client.connection.pool.name" = "test_pool",
        );
    }
}
