use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use apollo_opentelemetry::{span, span_attr};
use opentelemetry::KeyValue;
use opentelemetry::trace::SpanKind;

use redis::aio::{ConnectionLike as _, MultiplexedConnection};
use redis::{AsyncConnectionConfig, IntoConnectionInfo, RedisConnectionInfo, TlsCertificates};
use tower::Service;

use crate::config::{ConnectionMode, RedisConfig, TlsConfig};
use crate::error::RedisError;
use crate::ext::{cmd_operation, pipeline_operation};
use crate::instruments::Instruments;
use crate::request::{Payload, RedisRequest};
use crate::response::RedisResponse;

#[derive(Clone)]
enum Connection {
    Single(MultiplexedConnection),
    Cluster(redis::cluster_async::ClusterConnection),
}

impl redis::aio::ConnectionLike for Connection {
    fn req_packed_command<'a>(&'a mut self, cmd: &'a redis::Cmd) -> redis::RedisFuture<'a, redis::Value> {
        match self {
            Connection::Single(c) => c.req_packed_command(cmd),
            Connection::Cluster(c) => c.req_packed_command(cmd),
        }
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        match self {
            Connection::Single(c) => c.req_packed_commands(pipeline, offset, count),
            Connection::Cluster(c) => c.req_packed_commands(pipeline, offset, count),
        }
    }

    fn get_db(&self) -> i64 {
        match self {
            Connection::Single(c) => c.get_db(),
            Connection::Cluster(c) => c.get_db(),
        }
    }
}

struct Inner {
    conn: Connection,
    instruments: Instruments,
}

/// A named Redis connection.
///
/// Implements [`redis::aio::ConnectionLike`], so it works directly with
/// [`redis::AsyncCommands`] for single commands and pipelines.
///
/// Also implements [`tower::Service<RedisRequest>`] for middleware composition.
///
/// Operation names for OTel spans and metrics are derived automatically from
/// the command verb (e.g. `"GET"`, `"SET"`) or pipeline contents
/// (e.g. `"PIPELINE GET"`, `"MULTI SET"`).
///
/// # Example
///
/// ```no_run
/// use apollo_client_redis::{RedisConfig, RedisConnection};
/// use apollo_configuration::ParseYamlOptions;
/// use redis::AsyncCommands as _;
///
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let config: RedisConfig = apollo_configuration::parse_yaml(
///     "connection:\n  single:\n    url: redis://localhost:6379/0",
///     &ParseYamlOptions::default(),
/// )?;
///
/// let mut conn = RedisConnection::new("session-cache", &config).await?;
/// let value: Option<String> = conn.get("my-key").await?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct RedisConnection {
    inner: Arc<Inner>,
}

impl RedisConnection {
    /// Create a new Redis connection.
    ///
    /// The `name` labels this connection in OTel metrics and traces via the
    /// `db.client.connection.pool.name` attribute (e.g., `"session-cache"`).
    pub async fn new(name: &str, config: &RedisConfig) -> Result<Self, RedisError> {
        let async_config = build_async_config(config);

        let (conn, instruments) = match &config.connection {
            ConnectionMode::Single { url } => {
                let db_namespace = url.path().trim_start_matches('/');
                let db_namespace = if db_namespace.is_empty() { "0" } else { db_namespace };
                let server_address = url.host_str().unwrap_or("localhost").to_string();
                let default_port = if url.scheme() == "rediss" { 6380i64 } else { 6379i64 };
                let server_port = url.port().map(i64::from).unwrap_or(default_port);

                let mut conn_info = url.as_str().into_connection_info()?;
                apply_auth(&mut conn_info.redis, config);

                let client = build_single_client(conn_info, config.tls.as_ref())?;
                let conn = client
                    .get_multiplexed_async_connection_with_config(&async_config)
                    .await?;

                let instruments =
                    Instruments::new(name, db_namespace, &server_address, server_port);
                (Connection::Single(conn), instruments)
            }

            ConnectionMode::Cluster { nodes, read_from_replicas } => {
                let first = nodes.first().expect("validated non-empty");
                let server_address = first.host_str().unwrap_or("localhost").to_string();
                let default_port = if first.scheme() == "rediss" { 6380i64 } else { 6379i64 };
                let server_port = first.port().map(i64::from).unwrap_or(default_port);

                let node_infos = nodes
                    .iter()
                    .map(|url| {
                        let mut info = url.as_str().into_connection_info()?;
                        apply_auth(&mut info.redis, config);
                        Ok::<_, redis::RedisError>(info)
                    })
                    .collect::<Result<Vec<_>, _>>()?;

                let client = build_cluster_client(
                    node_infos,
                    *read_from_replicas,
                    config.tls.as_ref(),
                    config.connection_timeout.map(|d| *d),
                    config.response_timeout.map(|d| *d),
                )?;
                let conn = client.get_async_connection().await?;

                let instruments = Instruments::new(name, "0", &server_address, server_port);
                (Connection::Cluster(conn), instruments)
            }
        };

        Ok(Self { inner: Arc::new(Inner { conn, instruments }) })
    }

    fn telemetry(&self) -> WithTelemetry {
        WithTelemetry {
            conn: self.inner.conn.clone(),
            inner: Arc::clone(&self.inner),
        }
    }
}

/// Instrumented [`redis::aio::ConnectionLike`] wrapper.
///
/// Derives the OTel operation name from the command or pipeline at execution
/// time. Created internally by [`RedisConnection`].
struct WithTelemetry {
    conn: Connection,
    inner: Arc<Inner>,
}

impl redis::aio::ConnectionLike for WithTelemetry {
    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        let mut conn = self.conn.clone();
        let inner = Arc::clone(&self.inner);
        let operation = cmd_operation(cmd);
        Box::pin(async move {
            span!(
                operation.clone(),
                kind: SpanKind::Client,
                "db.system.name" = "redis",
                "db.namespace" = inner.instruments.db_namespace.as_str(),
                "db.client.connection.pool.name" = inner.instruments.pool_name.as_str(),
                "server.address" = inner.instruments.server_address.as_str(),
                "server.port" = inner.instruments.server_port,
                "db.operation.name" = operation.clone(),
                async move {
                    let mut metric_attrs = inner.instruments.metric_attrs(operation);
                    let start = std::time::Instant::now();
                    let result = conn.req_packed_command(cmd).await;
                    let duration = start.elapsed().as_secs_f64();
                    record_result(result, duration, &inner, &mut metric_attrs)
                }
            )
            .await
        })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        let mut conn = self.conn.clone();
        let inner = Arc::clone(&self.inner);
        let operation = pipeline_operation(pipeline, count);
        Box::pin(async move {
            span!(
                operation.clone(),
                kind: SpanKind::Client,
                "db.system.name" = "redis",
                "db.namespace" = inner.instruments.db_namespace.as_str(),
                "db.client.connection.pool.name" = inner.instruments.pool_name.as_str(),
                "server.address" = inner.instruments.server_address.as_str(),
                "server.port" = inner.instruments.server_port,
                "db.operation.name" = operation.clone(),
                async move {
                    let mut metric_attrs = inner.instruments.metric_attrs(operation);
                    let start = std::time::Instant::now();
                    let result = conn.req_packed_commands(pipeline, offset, count).await;
                    let duration = start.elapsed().as_secs_f64();
                    record_result(result, duration, &inner, &mut metric_attrs)
                }
            )
            .await
        })
    }

    fn get_db(&self) -> i64 {
        self.conn.get_db()
    }
}

fn record_result<T>(
    result: Result<T, redis::RedisError>,
    duration: f64,
    inner: &Inner,
    metric_attrs: &mut Vec<KeyValue>,
) -> Result<T, redis::RedisError> {
    match result {
        Ok(val) => {
            inner.instruments.histogram.record(duration, metric_attrs);
            Ok(val)
        }
        Err(err) => {
            let error_type = format!("{:?}", err.kind());
            span_attr!("error.type" = &error_type);
            metric_attrs.push(KeyValue::new("error.type", error_type));
            if let Some(code) = err.code() {
                span_attr!("db.response.status_code" = code);
                metric_attrs.push(KeyValue::new("db.response.status_code", code.to_string()));
            }
            inner.instruments.histogram.record(duration, metric_attrs);
            Err(err)
        }
    }
}

impl redis::aio::ConnectionLike for RedisConnection {
    fn req_packed_command<'a>(
        &'a mut self,
        cmd: &'a redis::Cmd,
    ) -> redis::RedisFuture<'a, redis::Value> {
        let mut tel = self.telemetry();
        Box::pin(async move { tel.req_packed_command(cmd).await })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> redis::RedisFuture<'a, Vec<redis::Value>> {
        let mut tel = self.telemetry();
        Box::pin(async move { tel.req_packed_commands(pipeline, offset, count).await })
    }

    fn get_db(&self) -> i64 {
        self.inner.instruments.db_namespace.parse().unwrap_or(0)
    }
}

impl Service<RedisRequest> for RedisConnection {
    type Response = RedisResponse;
    type Error = RedisError;
    type Future = Pin<Box<dyn Future<Output = Result<RedisResponse, RedisError>> + Send>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: RedisRequest) -> Self::Future {
        let mut tel = self.telemetry();
        let RedisRequest { extensions, payload } = req;
        Box::pin(async move {
            match payload {
                Payload::Cmd(cmd) => tel
                    .req_packed_command(&cmd)
                    .await
                    .map(|v| {
                        let mut resp = RedisResponse::value(v);
                        resp.extensions = extensions;
                        resp
                    })
                    .map_err(RedisError::Redis),
                Payload::Pipeline(pipe) => pipe
                    .query_async::<Vec<redis::Value>>(&mut tel)
                    .await
                    .map(|vs| {
                        let mut resp = RedisResponse::pipeline(vs);
                        resp.extensions = extensions;
                        resp
                    })
                    .map_err(RedisError::Redis),
            }
        })
    }
}

fn apply_auth(redis_info: &mut RedisConnectionInfo, config: &RedisConfig) {
    if let Some(u) = &config.username {
        redis_info.username = Some(u.clone());
    }
    if let Some(p) = &config.password {
        redis_info.password = Some(p.clone());
    }
}

fn build_async_config(config: &RedisConfig) -> AsyncConnectionConfig {
    let mut cfg = AsyncConnectionConfig::new();
    if let Some(t) = config.connection_timeout {
        cfg = cfg.set_connection_timeout(*t);
    }
    if let Some(t) = config.response_timeout {
        cfg = cfg.set_response_timeout(*t);
    }
    cfg
}

fn build_tls_certs(tls: &TlsConfig) -> TlsCertificates {
    TlsCertificates {
        client_tls: match (&tls.client_cert, &tls.client_key) {
            (Some(cert), Some(key)) => Some(redis::ClientTlsConfig {
                client_cert: cert.as_bytes().to_vec(),
                client_key: key.as_bytes().to_vec(),
            }),
            _ => None,
        },
        root_cert: tls.ca_cert.as_ref().map(|c| c.as_bytes().to_vec()),
    }
}

fn build_single_client(
    conn_info: redis::ConnectionInfo,
    tls: Option<&TlsConfig>,
) -> Result<redis::Client, RedisError> {
    match tls {
        None => Ok(redis::Client::open(conn_info)?),
        Some(tls_cfg) => Ok(redis::Client::build_with_tls(conn_info, build_tls_certs(tls_cfg))?),
    }
}

fn build_cluster_client(
    nodes: Vec<redis::ConnectionInfo>,
    read_from_replicas: bool,
    tls: Option<&TlsConfig>,
    connection_timeout: Option<std::time::Duration>,
    response_timeout: Option<std::time::Duration>,
) -> Result<redis::cluster::ClusterClient, RedisError> {
    let mut builder = redis::cluster::ClusterClient::builder(nodes);
    if read_from_replicas {
        builder = builder.read_from_replicas();
    }
    if let Some(t) = connection_timeout {
        builder = builder.connection_timeout(t);
    }
    if let Some(t) = response_timeout {
        builder = builder.response_timeout(t);
    }
    if let Some(tls_cfg) = tls {
        if tls_cfg.insecure {
            builder = builder.tls(redis::TlsMode::Insecure);
        } else {
            builder = builder.certs(build_tls_certs(tls_cfg));
        }
    }
    Ok(builder.build()?)
}
