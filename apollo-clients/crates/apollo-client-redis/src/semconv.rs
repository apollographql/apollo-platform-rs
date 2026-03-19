//! Implements OTel semantic conventions + Redis client extensions.
//!
//! Reference:
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-metrics/>
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-spans/>
//! - <https://redis.io/docs/latest/develop/clients/observability/>

use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;
use std::time::Instant;

use apollo_opentelemetry::default_instrumentation_scope;
use apollo_opentelemetry::span;
use bb8::Pool;
use opentelemetry::Context;
use opentelemetry::KeyValue;
use opentelemetry::metrics::Counter;
use opentelemetry::metrics::Histogram;
use opentelemetry::metrics::ObservableGauge;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::TraceContextExt;
use opentelemetry_semantic_conventions::attribute;
use opentelemetry_semantic_conventions::metric;
use redis::Cmd;
use redis::ErrorKind;
use redis::Pipeline;
use redis::RedisError;

const SYSTEM_NAME: &str = "redis";

/// Return the name for a command per OTel semantic conventions for `db.operation.name`.
fn cmd_operation_name(cmd: &Cmd) -> Option<&str> {
    cmd.args_iter().next().and_then(|value| {
        let redis::Arg::Simple(value) = value else {
            return None;
        };
        std::str::from_utf8(value).ok()
    })
}

/// Return the name for a pipeline per OTel semantic conventions for `db.operation.name`.
fn pipeline_operation_name(pipeline: &Pipeline) -> &str {
    let mut operation_names = pipeline.cmd_iter().map(cmd_operation_name);
    operation_names
        .next()
        .filter(|a| operation_names.all(|b| *a == b))
        .flatten()
        .unwrap_or("PIPELINE")
}

fn operation_span_name(attributes: &[KeyValue]) -> String {
    attributes
        .iter()
        .find(|kv| kv.key.as_str() == attribute::DB_OPERATION_NAME)
        .map(|kv| kv.value.as_str().to_string())
        .unwrap_or_else(|| SYSTEM_NAME.to_string())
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
    pub(crate) fn new<M>(pool: Pool<M>) -> Self
    where
        M: bb8::ManageConnection,
    {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        let library = format!("{}:{}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

        let name_attrs: Vec<KeyValue> = vec![
            // db.client.connection.pool.name
        ];

        let base_attrs = vec![
            KeyValue::new("redis.client.library", library),
            KeyValue::new(attribute::DB_SYSTEM_NAME, SYSTEM_NAME),
            // TODO
            // KeyValue::new(attribute::DB_NAMESPACE, pool.inner.get_db()),
        ];

        let mut live_attrs = base_attrs.clone();
        live_attrs.push(KeyValue::new("db.client.connection.state", "live"));

        let mut idle_attrs = base_attrs.clone();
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
                        instrument.observe(pending_requests, &base_attrs);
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

#[derive(Debug)]
pub(crate) struct OperationMetrics {
    db_client_operation_duration: Histogram<f64>,
}

impl OperationMetrics {
    fn new() -> Self {
        let meter =
            opentelemetry::global::meter_with_scope(default_instrumentation_scope!().clone());

        Self {
            db_client_operation_duration: meter
                .f64_histogram(metric::DB_CLIENT_OPERATION_DURATION)
                .with_description(
                    "Command duration from the application's point of view (includes retries)",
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
}

impl<P> WithConnectionTelemetry<P> {
    pub fn new(inner: P) -> Self {
        Self {
            inner,
            metrics: Arc::new(ConnectionMetrics::new()),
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
        // TODO: this should use a single Arc<OperationMetrics>
        let start = Instant::now();
        let result = self.inner.connect().await.map(WithOperationTelemetry::new);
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

/// A wrapper for redis connections that adds telemetry to submitted commands according to OTel
/// semantic conventions.
///
/// Aborted commands (i.e. when the result future is dropped) produce incomplete spans and may not
/// produce metrics.
#[derive(Clone, Debug)]
pub struct WithOperationTelemetry<C> {
    inner: C,
    metrics: Arc<OperationMetrics>,
}

impl<C> WithOperationTelemetry<C> {
    pub fn new(inner: C) -> Self {
        Self {
            inner,
            metrics: Arc::new(OperationMetrics::new()),
        }
    }
}

impl<C> Deref for WithOperationTelemetry<C> {
    type Target = C;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<C> DerefMut for WithOperationTelemetry<C> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

impl<C> WithOperationTelemetry<C>
where
    C: redis::aio::ConnectionLike,
{
    fn connection_attributes(&self) -> Vec<KeyValue> {
        let library = format!("{}:{}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));

        vec![
            KeyValue::new("redis.client.library", library),
            KeyValue::new(attribute::DB_SYSTEM_NAME, SYSTEM_NAME),
            KeyValue::new(attribute::DB_NAMESPACE, self.inner.get_db()),
        ]
    }

    fn cmd_attributes(&self, cmd: &Cmd) -> Vec<KeyValue> {
        let mut attrs = self.connection_attributes();
        if let Some(operation_name) = cmd_operation_name(cmd) {
            attrs.push(KeyValue::new(
                attribute::DB_OPERATION_NAME,
                operation_name.to_string(),
            ));
        }
        // TODO: retry attempts
        attrs
    }

    fn pipeline_attributes(&self, pipeline: &Pipeline) -> Vec<KeyValue> {
        let mut attrs = self.connection_attributes();
        attrs.push(KeyValue::new(
            attribute::DB_OPERATION_BATCH_SIZE,
            pipeline.len() as i64,
        ));
        attrs.push(KeyValue::new(
            attribute::DB_OPERATION_NAME,
            pipeline_operation_name(pipeline).to_string(),
        ));
        // TODO: retry attempts
        attrs
    }

    fn error_attributes(&self, error: &RedisError) -> impl Iterator<Item = KeyValue> {
        let error_type = match error.kind() {
            ErrorKind::Server(server) => format!("{server:?}"),
            kind => format!("{kind:?}"),
        };

        [
            Some(KeyValue::new(attribute::ERROR_TYPE, error_type)),
            error
                .code()
                .map(|code| KeyValue::new(attribute::DB_RESPONSE_STATUS_CODE, code.to_string())),
            // TODO: error.category() is too fine-grained
            // Some(KeyValue::new("redis.client.errors.category", error.category().to_string())),
        ]
        .into_iter()
        .flatten()
    }
}

impl<C> redis::aio::ConnectionLike for WithOperationTelemetry<C>
where
    C: redis::aio::ConnectionLike + Send,
{
    fn get_db(&self) -> i64 {
        self.inner.get_db()
    }

    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        let mut attrs = self.cmd_attributes(cmd);

        Box::pin(
            span!(operation_span_name(&attrs), kind: SpanKind::Client, async move {
                Context::current()
                    .span()
                    .set_attributes(attrs.iter().cloned());

                let start = Instant::now();
                let result = self.inner.req_packed_command(cmd).await;
                let duration = start.elapsed().as_secs_f64();

                if let Err(error) = &result {
                    // We have to record the attributes in two places!
                    attrs.extend(self.error_attributes(error));
                    Context::current()
                        .span()
                        .set_attributes(self.error_attributes(error));
                }

                self.metrics
                    .db_client_operation_duration
                    .record(duration, &attrs);

                result
            }),
        )
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        let mut attrs = self.pipeline_attributes(pipeline);

        Box::pin(
            span!(operation_span_name(&attrs), kind: SpanKind::Client, async move {
                Context::current()
                    .span()
                    .set_attributes(attrs.iter().cloned());

                let start = Instant::now();
                let result = self
                    .inner
                    .req_packed_commands(pipeline, offset, count)
                    .await;
                let duration = start.elapsed().as_secs_f64();

                if let Err(error) = &result {
                    // We have to record the attributes in two places!
                    attrs.extend(self.error_attributes(error));
                    Context::current()
                        .span()
                        .set_attributes(self.error_attributes(error));
                }

                self.metrics
                    .db_client_operation_duration
                    .record(duration, &attrs);

                result
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use apollo_opentelemetry_test::{
        TelemetryContext, assert_metric, assert_metrics_snapshot, assert_spans_snapshot,
    };
    use redis::AsyncTypedCommands;

    use super::*;

    #[test]
    fn cmd_name() {
        assert_eq!(cmd_operation_name(&Cmd::get("key")), Some("GET"));
        assert_eq!(cmd_operation_name(&Cmd::new()), None);
        assert_eq!(
            cmd_operation_name(Cmd::new().arg("SET").arg("key").arg(67)),
            Some("SET")
        );
        assert_eq!(
            cmd_operation_name(redis::cmd("DEL").arg("key")),
            Some("DEL")
        );
    }

    #[test]
    fn pipeline_name() {
        assert_eq!(
            pipeline_operation_name(redis::pipe().get("key").get("key2")),
            "GET"
        );
        assert_eq!(
            pipeline_operation_name(redis::pipe().get("key").set("key", 2)),
            "PIPELINE"
        );
    }

    struct MockConnection {
        responses: Vec<redis::RedisResult<redis::Value>>,
    }

    impl MockConnection {
        fn new(responses: Vec<redis::RedisResult<redis::Value>>) -> Self {
            Self { responses }
        }
    }

    impl redis::aio::ConnectionLike for MockConnection {
        fn get_db(&self) -> i64 {
            0
        }

        fn req_packed_command<'a>(
            &'a mut self,
            _cmd: &'a Cmd,
        ) -> redis::RedisFuture<'a, redis::Value> {
            Box::pin(std::future::ready(self.responses.remove(0)))
        }

        fn req_packed_commands<'a>(
            &'a mut self,
            _pipeline: &'a Pipeline,
            _offset: usize,
            _count: usize,
        ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
            unimplemented!()
        }
    }

    #[tokio::test]
    async fn db_client_operation_duration_metric() {
        let cx = TelemetryContext::new();

        let connection = MockConnection::new(vec![
            Ok(redis::Value::Int(67)), // GET
        ]);
        let mut connection = WithOperationTelemetry::new(connection);

        connection.get("key").await.expect("mocked response");

        assert_metric!(
            cx,
            "db.client.operation.duration",
            "db.system.name" = "redis",
            "db.operation.name" = "GET",
            "db.namespace" = 0,
        );
    }

    #[tokio::test]
    async fn db_client_operation_duration_metric_error() {
        let cx = TelemetryContext::new();

        let connection = MockConnection::new(vec![
            Err(redis::RedisError::from((
                redis::ErrorKind::Server(redis::ServerErrorKind::ReadOnly),
                "server error",
            ))),
            Err(redis::RedisError::from((
                redis::ErrorKind::Client,
                "client error",
            ))),
        ]);
        let mut connection = WithOperationTelemetry::new(connection);

        connection.set("key", 1).await.expect_err("mocked error");
        assert_metric!(
            cx,
            "db.client.operation.duration",
            "db.system.name" = "redis",
            "db.operation.name" = "SET",
            "db.namespace" = 0,
            "db.response.status_code" = "READONLY",
            "error.type" = "ReadOnly",
        );

        connection.set("key", 1).await.expect_err("mocked error");
        assert_metric!(
            cx,
            "db.client.operation.duration",
            "db.system.name" = "redis",
            "db.operation.name" = "SET",
            "db.namespace" = 0,
            "error.type" = "Client",
        );
    }

    #[tokio::test]
    async fn db_client_operation_span() {
        let cx = TelemetryContext::new();

        let connection = MockConnection::new(vec![
            Ok(redis::Value::Int(67)), // GET
        ]);
        let mut connection = WithOperationTelemetry::new(connection);

        connection.get("key").await.expect("mocked response");

        assert_spans_snapshot!(cx, @r#"
        - name: GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.namespace: "0"
            db.operation.name: GET
            db.system.name: redis
            redis.client.library: "apollo-client-redis:0.0.0"
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn db_client_operation_span_error() {
        let cx = TelemetryContext::new();

        let connection = MockConnection::new(vec![Err(redis::RedisError::from((
            redis::ErrorKind::Server(redis::ServerErrorKind::ReadOnly),
            "server error",
        )))]);
        let mut connection = WithOperationTelemetry::new(connection);

        connection.get("key").await.expect_err("mocked error");

        assert_spans_snapshot!(cx, @r#"
        - name: GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.namespace: "0"
            db.operation.name: GET
            db.response.status_code: READONLY
            db.system.name: redis
            error.type: ReadOnly
            redis.client.library: "apollo-client-redis:0.0.0"
          status: "Error { description: \"server error - Server(ReadOnly)\" }"
        "#);
    }

    struct NoopManager;
    impl bb8::ManageConnection for NoopManager {
        type Connection = MockConnection;
        type Error = std::convert::Infallible;

        async fn connect(&self) -> Result<Self::Connection, Self::Error> {
            Ok(MockConnection::new(vec![]))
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

        let pool = Pool::builder()
            .max_size(10)
            .min_idle(2)
            .build(NoopManager)
            .await
            .unwrap();

        let _metrics = PoolMetrics::new(pool);

        // Of particular attention: `connection.state=idle` must report 2
        // TODO(@goto-bus-stop): remove redis.client.library from snapshots
        assert_metrics_snapshot!(cx, @r#"
        - name: db.client.connection.count
          description: Current connections by state
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.client.connection.state: idle
                  db.system.name: redis
                  redis.client.library: "apollo-client-redis:0.0.0"
                value: 2
              - attributes:
                  db.client.connection.state: live
                  db.system.name: redis
                  redis.client.library: "apollo-client-redis:0.0.0"
                value: 0
        - name: db.client.connection.idle.max
          description: The maximum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - value: 10
        - name: db.client.connection.idle.min
          description: The minimum number of idle open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - value: 2
        - name: db.client.connection.max
          description: The maximum number of open connections allowed
          unit: "{connection}"
          data:
            type: Gauge
            data_points:
              - value: 10
        - name: db.client.connection.pending_requests
          description: Current pending requests for an open connection
          unit: "{request}"
          data:
            type: Gauge
            data_points:
              - attributes:
                  db.system.name: redis
                  redis.client.library: "apollo-client-redis:0.0.0"
                value: 0
        "#);
    }
}
