//! Redis client for Apollo platform.
//!
//! This crate provides:
//! - Redis protocol communication
//! - Connection pooling
//! - Command execution
//! - Pub/sub support
//! - Cluster support

#![forbid(unsafe_code)]
// #![warn(missing_docs)]

use apollo_opentelemetry::span;
use apollo_opentelemetry::span_attr;
use opentelemetry::trace::SpanKind;
use redis::Cmd;
use redis::Pipeline;
use redis::RedisError;
use redis::Value;
use redis::aio::MultiplexedConnection;
use std::pin::Pin;
use std::task::Poll;
use tower::Service;
use tower::ServiceExt;

pub use redis::AsyncCommands;
pub use redis::AsyncTypedCommands;

#[derive(Clone)]
pub struct RedisClient {
    connection: MultiplexedConnection,
}

impl RedisClient {
    pub fn new(connection: MultiplexedConnection) -> Self {
        Self { connection }
    }
}

const SYSTEM_NAME: &str = "redis";

/// Return a value for use as the `db.operation.name` according to OTel semantic conventions.
fn cmd_operation_name(cmd: &Cmd) -> Option<String> {
    cmd.args_iter()
        .next()
        .and_then(|value| {
            let redis::Arg::Simple(value) = value else {
                return None;
            };
            std::str::from_utf8(value).ok()
        })
        .map(ToString::to_string)
}

/// Return a value for use as the `db.operation.name` according to OTel semantic conventions:
/// - A command name if all commands in the pipeline use the same command
/// - "PIPELINE" if various commands are used
fn pipeline_operation_name(pipeline: &Pipeline) -> String {
    let mut operation_names = pipeline.cmd_iter().map(cmd_operation_name);
    operation_names
        .next()
        .filter(|a| operation_names.all(|b| *a == b))
        .flatten()
        .unwrap_or_else(|| "PIPELINE".to_string())
}

impl redis::aio::ConnectionLike for RedisClient {
    fn get_db(&self) -> i64 {
        self.connection.get_db()
    }

    fn req_packed_command<'a>(&'a mut self, cmd: &'a Cmd) -> redis::RedisFuture<'a, Value> {
        Box::pin(async move {
            let operation_name = cmd_operation_name(cmd);
            let span_name = operation_name.as_deref().unwrap_or(SYSTEM_NAME).to_string();

            span!(
                span_name,
                kind: SpanKind::Client,
                "db.operation.name" = operation_name,
                "db.system.name" = SYSTEM_NAME,
                async { self.connection.req_packed_command(cmd).await }
            )
            .await
        })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<Value>> {
        let operation_name = pipeline_operation_name(pipeline);

        Box::pin(async move {
            span!(
                operation_name,
                kind: SpanKind::Client,
                "db.operation.name" = operation_name,
                "db.system.name" = SYSTEM_NAME,
                "db.operation.batch.size" = pipeline.len(),
                async { self.connection.req_packed_commands(pipeline, offset, count).await }
            )
            .await
        })
    }
}

#[derive(Clone)]
pub struct RedisService {
    connection: MultiplexedConnection,
}

impl RedisService {
    // TODO get some config here probably
    // Note a MultiplexedConnection is actually a _single_ network connection as far as I
    // understand. Maybe we would want a connection pool?
    // Could also consider a Box<dyn ConnectionLike> to support many kinds of connections if
    // necessary
    pub fn new(connection: MultiplexedConnection) -> Self {
        Self { connection }
    }
}

pub enum RedisRequest {
    Cmd(Cmd),
    Pipeline(Pipeline),
}

impl From<Cmd> for RedisRequest {
    fn from(value: Cmd) -> Self {
        Self::Cmd(value)
    }
}

impl From<Pipeline> for RedisRequest {
    fn from(value: Pipeline) -> Self {
        Self::Pipeline(value)
    }
}

impl tower::Service<RedisRequest> for RedisService {
    type Error = RedisError;
    type Response = Value;
    type Future =
        Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send + 'static>>;

    fn poll_ready(&mut self, _cx: &mut std::task::Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: RedisRequest) -> Self::Future {
        const SYSTEM_NAME: &str = "redis";
        let mut connection = self.connection.clone();
        Box::pin(async move {
            match req {
                RedisRequest::Cmd(cmd) => {
                    let operation_name = cmd_operation_name(&cmd);
                    let span_name = operation_name.as_deref().unwrap_or(SYSTEM_NAME).to_string();

                    span!(
                        span_name,
                        kind: SpanKind::Client,
                        "db.operation.name" = operation_name,
                        "db.system.name" = SYSTEM_NAME,
                        async move {
                            let result = cmd.query_async(&mut connection).await;
                            if let Err(err) = &result && let Some(code) = err.code() {
                                span_attr!("db.response.status_code" = code);
                            }
                            result
                        }
                    )
                    .await
                }
                RedisRequest::Pipeline(pipeline) => {
                    let operation_name = pipeline_operation_name(&pipeline);

                    span!(
                        operation_name,
                        kind: SpanKind::Client,
                        "db.operation.name" = operation_name,
                        "db.system.name" = SYSTEM_NAME,
                        "db.operation.batch.size" = pipeline.len(),
                        async move {
                            pipeline.query_async(&mut connection).await
                        }
                    )
                    .await
                }
            }
        })
    }
}

#[derive(Clone)]
pub struct ServiceConnection<S> {
    inner: S,
}

impl<S> ServiceConnection<S> {
    pub fn new(inner: S) -> Self {
        Self { inner }
    }
}

impl<S> redis::aio::ConnectionLike for ServiceConnection<S>
where
    S: Service<RedisRequest, Response = Value> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Error: Into<tower::BoxError>,
{
    fn get_db(&self) -> i64 {
        0
    }

    fn req_packed_command<'a>(&'a mut self, cmd: &'a Cmd) -> redis::RedisFuture<'a, Value> {
        let cmd = cmd.clone();

        Box::pin(async move {
            let service = self.inner.ready().await.map_err(|err| {
                RedisError::from((
                    redis::ErrorKind::Client,
                    "RedisService not ready",
                    err.into().to_string(),
                ))
            })?;

            service.call(cmd.into()).await.map_err(|err| {
                match err.into().downcast::<RedisError>() {
                    Ok(redis_err) => *redis_err,
                    Err(err) => RedisError::from((
                        redis::ErrorKind::Client,
                        "RedisService failed",
                        err.to_string(),
                    )),
                }
            })
        })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<Value>> {
        let pipeline = pipeline.clone();

        Box::pin(async move {
            let service = self.inner.ready().await.map_err(|err| {
                RedisError::from((
                    redis::ErrorKind::Client,
                    "RedisService not ready",
                    err.into().to_string(),
                ))
            })?;

            service
                .call(pipeline.into())
                .await
                .map(|_value| todo!("value should be vec"))
                .map_err(|err| match err.into().downcast::<RedisError>() {
                    Ok(redis_err) => *redis_err,
                    Err(err) => RedisError::from((
                        redis::ErrorKind::Client,
                        "RedisService failed",
                        err.to_string(),
                    )),
                })
        })
    }
}
