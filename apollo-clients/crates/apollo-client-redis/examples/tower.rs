use apollo_client_redis::RedisService;
use apollo_client_redis::ServiceConnection;
use apollo_opentelemetry_test::TelemetryContext;
use apollo_opentelemetry_test::assert_spans_snapshot;
use apollo_qos::concurrency_limit::ConcurrencyLimitLayer;
use apollo_qos::timeout::TimeoutLayer;
use redis::AsyncTypedCommands as _;
use redis::FromRedisValue;
use std::num::NonZeroUsize;
use std::time::Duration;
use tower::Service as _;
use tower::ServiceBuilder;
use tower::ServiceExt as _;

#[tokio::main]
async fn main() {
    let cx = TelemetryContext::new();

    let client = redis::Client::open("redis://127.0.0.1/").unwrap();
    let connection = client.get_multiplexed_async_connection().await.unwrap();

    let concurrency_limit = NonZeroUsize::new(5).unwrap();

    let mut service = ServiceBuilder::new()
        .layer(ConcurrencyLimitLayer::new("redis", concurrency_limit))
        .layer(TimeoutLayer::new(Duration::from_millis(50)))
        .service(RedisService::new(connection));

    let mut redis = ServiceConnection::new(service.clone());

    redis.set("arbitrary-key", "arbitrary-value").await.unwrap();

    let mut set = tokio::task::JoinSet::new();
    // Demonstrate explicitly readied service syntax
    // AND the redis client syntax
    for i in 0..12 {
        if i % 2 == 0 {
            let service = service.clone();
            set.spawn(async move {
                let value = service
                    .oneshot(redis::Cmd::get("arbitrary-key").into())
                    .await?;
                let s = Option::<String>::from_redis_value(value)?;
                Ok::<_, tower::BoxError>(s)
            });
        } else {
            let mut redis = redis.clone();
            set.spawn(async move {
                redis
                    .get("arbitrary-key")
                    .await
                    // Turn RedisError back into BoxError for compat w/ other branch
                    .map_err(Into::into)
            });
        }
    }

    dbg!(set.join_all().await);

    assert_spans_snapshot!(cx, @r"
    - name: SET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: SET
        db.system.name: redis
      status: Ok
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: GET
        db.system.name: redis
      status: Ok
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: GET
        db.system.name: redis
      status: Ok
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: GET
        db.system.name: redis
      status: Ok
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: GET
        db.system.name: redis
      status: Ok
    - name: GET
      span_kind: Client
      is_sampled: true
      attributes:
        db.operation.name: GET
        db.system.name: redis
      status: Ok
    ");
}
