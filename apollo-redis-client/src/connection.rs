//! Implements OTel semantic conventions + Redis client extensions for individual connections.
//!
//! Reference:
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-metrics/>
//! - <https://opentelemetry.io/docs/specs/semconv/db/database-spans/>

use std::ops::Deref;
use std::ops::DerefMut;
use std::sync::Arc;

use apollo_opentelemetry::span;
use apollo_opentelemetry::span_err;
use apollo_opentelemetry::span_ok;
use opentelemetry::Context;
use opentelemetry::KeyValue;
use opentelemetry::trace::FutureExt as _;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::TraceContextExt as _;
use opentelemetry_semantic_conventions::attribute;
use redis::Cmd;
use redis::ErrorKind;
use redis::Pipeline;
use redis::RedisError;

use crate::metrics::Metrics;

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
fn pipeline_operation_name(pipeline: &Pipeline) -> String {
    let mut operation_names = pipeline.cmd_iter().map(cmd_operation_name);
    operation_names
        .next()
        .filter(|a| operation_names.all(|b| *a == b))
        .flatten()
        .map(|name| format!("PIPELINE {name}"))
        .unwrap_or_else(|| "PIPELINE".to_string())
}

/// Return the name for a database operation span per OTel semantic conventions.
fn operation_span_name(attributes: &[KeyValue]) -> String {
    attributes
        .iter()
        .find(|kv| kv.key.as_str() == attribute::DB_OPERATION_NAME)
        .map(|kv| kv.value.as_str().to_string())
        .unwrap_or_else(|| crate::SYSTEM_NAME.to_string())
}

/// A wrapper for Redis connections that adds telemetry to submitted commands according to OTel
/// semantic conventions.
///
/// Aborted commands (i.e. when the result future is dropped) produce incomplete spans and may not
/// produce metrics.
#[derive(Clone, Debug)]
pub struct WithOperationTelemetry<C> {
    inner: C,
    metrics: Arc<Metrics>,
}

impl<C> WithOperationTelemetry<C> {
    pub(crate) fn new(inner: C, metrics: Arc<Metrics>) -> Self {
        Self { inner, metrics }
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
    fn cmd_attributes(&self, cmd: &Cmd) -> Vec<KeyValue> {
        let mut attrs = self.metrics.attributes.to_vec();
        attrs.push(KeyValue::new(attribute::DB_NAMESPACE, self.inner.get_db()));
        if let Some(operation_name) = cmd_operation_name(cmd) {
            attrs.push(KeyValue::new(
                attribute::DB_OPERATION_NAME,
                operation_name.to_string(),
            ));
        }
        attrs
    }

    fn pipeline_attributes(&self, pipeline: &Pipeline) -> Vec<KeyValue> {
        let mut attrs = self.metrics.attributes.to_vec();
        attrs.push(KeyValue::new(attribute::DB_NAMESPACE, self.inner.get_db()));
        // Semconv says db.operation.batch.size SHOULD NOT be 1
        if pipeline.len() > 1 {
            attrs.push(KeyValue::new(
                attribute::DB_OPERATION_BATCH_SIZE,
                pipeline.len() as i64,
            ));
        }
        attrs.push(KeyValue::new(
            attribute::DB_OPERATION_NAME,
            pipeline_operation_name(pipeline),
        ));
        attrs
    }

    fn error_attributes(&self, error: &RedisError) -> impl Iterator<Item = KeyValue> {
        let error_type = match error.kind() {
            ErrorKind::Server(server) => format!("{server:?}"),
            _ if error.is_timeout() => "Timeout".to_string(),
            kind => format!("{kind:?}"),
        };

        [
            Some(KeyValue::new(attribute::ERROR_TYPE, error_type)),
            error
                .code()
                .map(|code| KeyValue::new(attribute::DB_RESPONSE_STATUS_CODE, code.to_string())),
        ]
        .into_iter()
        .flatten()
    }
}

/// Return a response error if the value contains one, anywhere.
fn redis_value_error(value: &redis::Value) -> Option<&redis::ServerError> {
    fn redis_kv_error((key, value): &(redis::Value, redis::Value)) -> Option<&redis::ServerError> {
        redis_value_error(key).or_else(|| redis_value_error(value))
    }

    match value {
        redis::Value::ServerError(err) => Some(err),
        redis::Value::Array(list) | redis::Value::Set(list) => {
            list.iter().find_map(redis_value_error)
        }
        redis::Value::Push { kind: _, data } => data.iter().find_map(redis_value_error),
        redis::Value::Attribute { data, attributes } => {
            redis_value_error(data).or_else(|| attributes.iter().find_map(redis_kv_error))
        }
        redis::Value::Map(list) => list.iter().find_map(redis_kv_error),
        redis::Value::Nil | redis::Value::Okay => None,
        redis::Value::Int(_) | redis::Value::BigNumber(_) | redis::Value::Double(_) => None,
        redis::Value::BulkString(_)
        | redis::Value::SimpleString(_)
        | redis::Value::VerbatimString { .. } => None,
        // The enum is non-exhaustive, but we should add explicit branches when new ones are
        // introduced to make sure we don't miss anything.
        _ => None,
    }
}

/// Returns an error if the given command response contains one.
fn redis_command_error(result: &redis::RedisResult<redis::Value>) -> Option<redis::RedisError> {
    match result {
        Err(err) => Some(err.clone()),
        Ok(value) => redis_value_error(value).map(|err| err.clone().into()),
    }
}

/// Returns an error if the given pipeline response contains one.
fn redis_pipeline_error(
    result: &redis::RedisResult<Vec<redis::Value>>,
) -> Option<redis::RedisError> {
    match result {
        Err(err) => Some(err.clone()),
        Ok(value) => value
            .iter()
            .find_map(redis_value_error)
            .map(|err| err.clone().into()),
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
        let attrs = self.cmd_attributes(cmd);
        let cx =
            Context::current_with_span(span!(operation_span_name(&attrs), kind: SpanKind::Client));

        Box::pin(
            async move {
                let mut guard = self
                    .metrics
                    .record_operation_duration_on_drop(Default::default());

                Context::current()
                    .span()
                    .set_attributes(attrs.iter().cloned());
                for attr in attrs {
                    // `.cmd_attributes()` duplicates some attributes from
                    // `.record_operation_duration_on_drop`. This is slightly wasteful but at least
                    // we can make the metric and the span use the same attributes.
                    guard.set(attr);
                }

                let result = self.inner.req_packed_command(cmd).await;

                if let Some(error) = redis_command_error(&result) {
                    // We have to record the attributes on the metric _and_ on the span.
                    // Creating the attributes twice seems easier than an intermediate allocation...
                    for attr in self.error_attributes(&error) {
                        guard.set(attr);
                    }
                    Context::current()
                        .span()
                        .set_attributes(self.error_attributes(&error));
                    span_err!("{error}");
                } else {
                    span_ok!();
                }

                guard.finish();

                result
            }
            .with_context(cx),
        )
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        let attrs = self.pipeline_attributes(pipeline);
        let cx =
            Context::current_with_span(span!(operation_span_name(&attrs), kind: SpanKind::Client));
        Box::pin(
            async move {
                let mut guard = self
                    .metrics
                    .record_operation_duration_on_drop(Default::default());

                Context::current()
                    .span()
                    .set_attributes(attrs.iter().cloned());
                for attr in attrs {
                    // `.pipeline_attributes()` duplicates some attributes from
                    // `.record_operation_duration_on_drop`. This is slightly wasteful but at least
                    // we can make the metric and the span use the same attributes.
                    guard.set(attr);
                }

                let result = self
                    .inner
                    .req_packed_commands(pipeline, offset, count)
                    .await;

                if let Some(error) = redis_pipeline_error(&result) {
                    // We have to record the attributes on the metric _and_ on the span.
                    // Creating the attributes twice seems easier than an intermediate allocation...
                    for attr in self.error_attributes(&error) {
                        guard.set(attr);
                    }
                    Context::current()
                        .span()
                        .set_attributes(self.error_attributes(&error));
                    span_err!("{error}");
                } else {
                    span_ok!();
                }

                guard.finish();

                result
            }
            .with_context(cx),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_metric;
    use apollo_opentelemetry_test::assert_metrics_snapshot;
    use apollo_opentelemetry_test::assert_span;
    use apollo_opentelemetry_test::assert_spans_snapshot;
    use opentelemetry::trace::Status;
    use opentelemetry_semantic_conventions::attribute;
    use redis::AsyncTypedCommands;

    use super::*;

    fn base_attributes(pool_name: &str) -> Arc<[KeyValue]> {
        vec![
            KeyValue::new(attribute::DB_SYSTEM_NAME, "redis"),
            KeyValue::new(
                attribute::DB_CLIENT_CONNECTION_POOL_NAME,
                Arc::from(pool_name),
            ),
        ]
        .into()
    }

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
            "PIPELINE GET"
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
            count: usize,
        ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
            Box::pin(std::future::ready(self.responses.drain(0..count).collect()))
        }
    }

    /// A mock connection that waits indefinitely instead of responding to commands.
    struct MockInfiniteWaitConnection;

    impl redis::aio::ConnectionLike for MockInfiniteWaitConnection {
        fn get_db(&self) -> i64 {
            0
        }

        fn req_packed_command<'a>(
            &'a mut self,
            _cmd: &'a Cmd,
        ) -> redis::RedisFuture<'a, redis::Value> {
            Box::pin(std::future::pending())
        }

        fn req_packed_commands<'a>(
            &'a mut self,
            _pipeline: &'a Pipeline,
            _offset: usize,
            _count: usize,
        ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test]
    async fn db_client_operation_duration_metric() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![
            Ok(redis::Value::Int(67)), // GET
        ]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        connection.get("key").await.expect("mocked response");

        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.system.name" = "redis",
            "db.operation.name" = "GET",
        );
    }

    #[tokio::test]
    async fn db_client_operation_duration_metric_error() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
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
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        connection.set("key", 1).await.expect_err("mocked error");
        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.system.name" = "redis",
            "db.operation.name" = "SET",
            "db.response.status_code" = "READONLY",
            "error.type" = "ReadOnly",
        );

        connection.set("key", 1).await.expect_err("mocked error");
        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.system.name" = "redis",
            "db.operation.name" = "SET",
            "error.type" = "Client",
        );
    }

    #[tokio::test]
    async fn db_client_operation_aborted() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockInfiniteWaitConnection;
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        tokio::time::timeout(Duration::from_millis(10), connection.set("key", 1))
            .await
            .expect_err("timed out");

        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.system.name" = "redis",
            "db.operation.name" = "SET",
            "error.type" = "aborted",
        );
        assert_span!(cx, "SET", status = Status::Unset);
    }

    #[tokio::test]
    async fn db_client_operation_span() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![
            Ok(redis::Value::Int(67)), // GET
        ]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        connection.get("key").await.expect("mocked response");

        assert_spans_snapshot!(cx, @r#"
        - name: GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.client.connection.pool.name: test_pool
            db.namespace: "0"
            db.operation.name: GET
            db.system.name: redis
          status: Ok
        "#);
    }

    #[tokio::test]
    async fn db_client_operation_span_error() {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![Err(redis::RedisError::from((
            redis::ErrorKind::Server(redis::ServerErrorKind::ReadOnly),
            "server error",
        )))]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        connection.get("key").await.expect_err("mocked error");

        assert_spans_snapshot!(cx, @r#"
        - name: GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.client.connection.pool.name: test_pool
            db.namespace: "0"
            db.operation.name: GET
            db.response.status_code: READONLY
            db.system.name: redis
            error.type: ReadOnly
          status: "Error: server error - Server(ReadOnly)"
        "#);
    }

    #[tokio::test]
    async fn db_client_operation_span_error_pipeline() -> Result<(), Box<dyn std::error::Error>> {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![
            Ok(redis::Value::Int(161)),
            Ok(redis::parse_redis_value(b"-ERR it broke\r\n")?),
            Ok(redis::Value::Int(161)),
        ]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        let Err(error) = redis::pipe()
            .get("key")
            .get("key")
            .get("key")
            .query_async::<()>(&mut connection)
            .await
        else {
            return Err("pipeline should return the server error".into());
        };
        assert_eq!(
            error.kind(),
            redis::ErrorKind::Server(redis::ServerErrorKind::ResponseError)
        );
        assert_eq!(error.code(), Some("ERR"));

        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.operation.name" = "PIPELINE GET",
            "db.operation.batch.size" = 3,
            "db.response.status_code" = "ERR",
            "error.type" = "ResponseError",
        );

        assert_spans_snapshot!(cx, @r#"
        - name: PIPELINE GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.client.connection.pool.name: test_pool
            db.namespace: "0"
            db.operation.batch.size: "3"
            db.operation.name: PIPELINE GET
            db.response.status_code: ERR
            db.system.name: redis
            error.type: ResponseError
          status: "Error: ResponseError: it broke"
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn db_operation_batch_size() -> Result<(), Box<dyn std::error::Error>> {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection =
            MockConnection::new(vec![Ok(redis::Value::Int(161)), Ok(redis::Value::Int(162))]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        let values = redis::pipe()
            .get("key")
            .get("key2")
            .query_async::<Vec<i64>>(&mut connection)
            .await?;
        assert_eq!(values, [161, 162]);

        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.client.connection.pool.name" = "test_pool",
            "db.operation.name" = "PIPELINE GET",
            "db.operation.batch.size" = 2,
            !"error.type",
        );

        assert_spans_snapshot!(cx, @r#"
        - name: PIPELINE GET
          span_kind: Client
          is_sampled: true
          attributes:
            db.client.connection.pool.name: test_pool
            db.namespace: "0"
            db.operation.batch.size: "2"
            db.operation.name: PIPELINE GET
            db.system.name: redis
          status: Ok
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn db_operation_batch_size_on_single_command_pipeline()
    -> Result<(), Box<dyn std::error::Error>> {
        let cx = TelemetryContext::new();

        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![Ok(redis::Value::Okay)]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        redis::pipe()
            .set("key", 1)
            .query_async::<()>(&mut connection)
            .await?;

        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.operation.name" = "PIPELINE SET",
            !"db.operation.batch.size",
            !"error.type",
        );

        assert_spans_snapshot!(cx, @r#"
        - name: PIPELINE SET
          span_kind: Client
          is_sampled: true
          attributes:
            db.client.connection.pool.name: test_pool
            db.namespace: "0"
            db.operation.name: PIPELINE SET
            db.system.name: redis
          status: Ok
        "#);
        Ok(())
    }

    #[tokio::test]
    async fn db_operation_batch_size_on_empty_pipeline() -> Result<(), Box<dyn std::error::Error>> {
        let cx = TelemetryContext::new();
        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let mut connection = WithOperationTelemetry::new(MockConnection::new(vec![]), metrics);

        let values = redis::pipe()
            .query_async::<Vec<redis::Value>>(&mut connection)
            .await?;
        assert!(values.is_empty());
        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.operation.name" = "PIPELINE",
            !"db.operation.batch.size",
            !"error.type",
        );
        assert_eq!(cx.spans().len(), 1);
        assert_span!(
            cx,
            "PIPELINE",
            status = Status::Ok,
            !"db.operation.batch.size"
        );
        Ok(())
    }

    #[tokio::test]
    async fn db_operation_batch_size_with_ignored_replies() -> Result<(), Box<dyn std::error::Error>>
    {
        let cx = TelemetryContext::new();
        let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
        let connection = MockConnection::new(vec![Ok(redis::Value::Okay), Ok(redis::Value::Okay)]);
        let mut connection = WithOperationTelemetry::new(connection, metrics);

        let values = redis::pipe()
            .set("key", 1)
            .ignore()
            .set("key2", 2)
            .ignore()
            .query_async::<Vec<redis::Value>>(&mut connection)
            .await?;
        assert!(values.is_empty());
        assert_metric!(
            cx,
            "db.client.operation.duration",
            count: 1,
            "db.operation.name" = "PIPELINE SET",
            "db.operation.batch.size" = 2,
            !"error.type",
        );
        assert_eq!(cx.spans().len(), 1);
        assert_span!(
            cx,
            "PIPELINE SET",
            status = Status::Ok,
            "db.operation.batch.size" = 2
        );
        Ok(())
    }

    #[tokio::test]
    async fn db_client_pipeline_transport_errors() -> Result<(), Box<dyn std::error::Error>> {
        for (kind, error_type) in [
            (std::io::ErrorKind::ConnectionReset, "Io"),
            (std::io::ErrorKind::TimedOut, "Timeout"),
        ] {
            let cx = TelemetryContext::new();
            let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
            let connection = MockConnection::new(vec![
                Ok(redis::Value::Int(161)),
                Err(std::io::Error::new(kind, "pipeline transport failed").into()),
            ]);
            let mut connection = WithOperationTelemetry::new(connection, metrics);

            let Err(error) = redis::pipe()
                .get("key")
                .get("key2")
                .query_async::<Vec<i64>>(&mut connection)
                .await
            else {
                return Err("pipeline should return the transport error".into());
            };
            assert_eq!(error.kind(), redis::ErrorKind::Io);
            assert_eq!(error.code(), None);
            assert_eq!(error.is_timeout(), kind == std::io::ErrorKind::TimedOut);
            assert_eq!(error.to_string(), "pipeline transport failed");
            assert_metric!(
                cx,
                "db.client.operation.duration",
                count: 1,
                "db.client.connection.pool.name" = "test_pool",
                "db.operation.name" = "PIPELINE GET",
                "db.operation.batch.size" = 2,
                "error.type" = error_type,
                !"db.response.status_code",
            );
            assert_eq!(cx.spans().len(), 1);
            assert_span!(
                cx,
                "PIPELINE GET",
                status = Status::Error { .. },
                "error.type" = error_type,
                !"db.response.status_code",
            );
        }
        Ok(())
    }

    #[tokio::test]
    async fn db_client_pipeline_cancellation() -> Result<(), Box<dyn std::error::Error>> {
        for use_timeout in [false, true] {
            let cx = TelemetryContext::new();
            let metrics = Arc::new(Metrics::new(base_attributes("test_pool")));
            let mut connection = WithOperationTelemetry::new(MockInfiniteWaitConnection, metrics);
            let mut pipeline = redis::pipe();
            pipeline.get("key").get("key2");
            drop(pipeline.query_async::<()>(&mut connection));
            insta::allow_duplicates! {
                assert_metrics_snapshot!(cx, @"[]");
            }
            assert!(cx.spans().is_empty());

            let mut future = Box::pin(pipeline.query_async::<()>(&mut connection));

            let mut task_cx = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(future.as_mut().poll(&mut task_cx).is_pending());
            insta::allow_duplicates! {
                assert_metrics_snapshot!(cx, @"[]");
            }
            if use_timeout {
                assert!(tokio::time::timeout(Duration::ZERO, future).await.is_err());
            } else {
                drop(future);
            }

            assert_metric!(
                cx,
                "db.client.operation.duration",
                count: 1,
                "db.client.connection.pool.name" = "test_pool",
                "db.operation.name" = "PIPELINE GET",
                "db.operation.batch.size" = 2,
                "error.type" = "aborted",
            );
            assert_eq!(cx.spans().len(), 1);
            assert_span!(cx, "PIPELINE GET", status = Status::Unset);
        }
        Ok(())
    }
}
