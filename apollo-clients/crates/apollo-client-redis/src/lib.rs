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

use redis::Cmd;
use redis::Pipeline;
use redis::RedisError;
use redis::Value;
use redis::aio::MultiplexedConnection;
use std::pin::Pin;

#[derive(Clone)]
pub struct RedisService {
    connection: MultiplexedConnection,
}

impl RedisService {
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

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        std::task::Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: RedisRequest) -> Self::Future {
        let mut connection = self.connection.clone();
        Box::pin(async move {
            match req {
                RedisRequest::Cmd(cmd) => cmd.query_async(&mut connection).await,
                RedisRequest::Pipeline(pipeline) => pipeline.query_async(&mut connection).await,
            }
        })
    }
}
