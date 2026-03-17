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
                    let operation_name = cmd
                        .args_iter()
                        .next()
                        .and_then(|value| {
                            let redis::Arg::Simple(value) = value else {
                                return None;
                            };
                            std::str::from_utf8(value).ok()
                        })
                        .map(ToString::to_string);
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
                    span!("redis",
                        kind: SpanKind::Client,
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
