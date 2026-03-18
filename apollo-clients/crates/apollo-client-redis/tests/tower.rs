use std::sync::OnceLock;

use apollo_client_redis::{RedisConfig, RedisConnection, RedisRequest, RedisResponse};
use apollo_configuration::ParseYamlOptions;
use apollo_qos::rate_limit::{RateLimitConfig, RateLimitKey, RateLimitLayer};
use testcontainers::ContainerAsync;
use testcontainers::runners::AsyncRunner as _;
use testcontainers_modules::redis::Redis as RedisImage;
use tower::ServiceExt as _;

fn redis_port() -> u16 {
    static PORT: OnceLock<u16> = OnceLock::new();
    *PORT.get_or_init(|| {
        std::thread::spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(async {
                    let container: ContainerAsync<RedisImage> =
                        RedisImage::default().start().await.expect("start redis");
                    let port = container.get_host_port_ipv4(6379).await.expect("get port");
                    std::mem::forget(container);
                    port
                })
        })
        .join()
        .unwrap()
    })
}

async fn conn() -> RedisConnection {
    let yaml = format!(
        "connection:\n  single:\n    url: redis://127.0.0.1:{}/0",
        redis_port()
    );
    let config: RedisConfig =
        apollo_configuration::parse_yaml(&yaml, &ParseYamlOptions::default())
            .expect("valid config");
    RedisConnection::new("test", &config).await.expect("connect")
}

fn rate_limit_config(limit: u32) -> RateLimitConfig {
    apollo_configuration::parse_yaml(
        &format!("period: 1s\nlimit: {limit}"),
        &ParseYamlOptions::default(),
    )
    .expect("valid config")
}

fn req_with_key(key: &str) -> RedisRequest {
    let mut req = RedisRequest::from(redis::cmd("GET").arg("tower_test_key").clone());
    req.extensions.insert(RateLimitKey::from(key.to_string()));
    req
}

/// Call a service and return the result, annotated to help type inference.
async fn call<S>(svc: &mut S, req: RedisRequest) -> Result<RedisResponse, tower::BoxError>
where
    S: tower::Service<RedisRequest, Response = RedisResponse, Error = tower::BoxError>,
{
    svc.ready().await?.call(req).await
}

#[tokio::test]
async fn rate_limit_passes_within_limit() {
    let mut svc = tower::ServiceBuilder::new()
        .layer(RateLimitLayer::with_key(
            "redis-cache",
            rate_limit_config(2),
            |req: &RedisRequest| {
                req.extensions
                    .get::<RateLimitKey>()
                    .cloned()
                    .ok_or_else(|| std::io::Error::other("missing rate limit key"))
            },
        ))
        .service(conn().await);

    for _ in 0..2 {
        call(&mut svc, req_with_key("user-1")).await.expect("within limit");
    }
}

#[tokio::test]
async fn rate_limit_rejects_over_limit() {
    let mut svc = tower::ServiceBuilder::new()
        .layer(RateLimitLayer::with_key(
            "redis-cache",
            rate_limit_config(1),
            |req: &RedisRequest| {
                req.extensions
                    .get::<RateLimitKey>()
                    .cloned()
                    .ok_or_else(|| std::io::Error::other("missing rate limit key"))
            },
        ))
        .service(conn().await);

    call(&mut svc, req_with_key("user-1")).await.expect("first passes");
    call(&mut svc, req_with_key("user-1")).await.unwrap_err();
}

#[tokio::test]
async fn rate_limit_is_per_key() {
    let mut svc = tower::ServiceBuilder::new()
        .layer(RateLimitLayer::with_key(
            "redis-cache",
            rate_limit_config(1),
            |req: &RedisRequest| {
                req.extensions
                    .get::<RateLimitKey>()
                    .cloned()
                    .ok_or_else(|| std::io::Error::other("missing rate limit key"))
            },
        ))
        .service(conn().await);

    // Each key has an independent bucket.
    call(&mut svc, req_with_key("user-1")).await.expect("user-1 first");
    call(&mut svc, req_with_key("user-2")).await.expect("user-2 independent");
    call(&mut svc, req_with_key("user-1")).await.unwrap_err();
}