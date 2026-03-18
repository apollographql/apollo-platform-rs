use std::sync::OnceLock;

use apollo_client_redis::{RedisConfig, RedisConnection};
use apollo_configuration::ParseYamlOptions;
use redis::AsyncCommands as _;
use testcontainers::ContainerAsync;
use testcontainers::runners::AsyncRunner as _;
use testcontainers_modules::redis::Redis as RedisImage;

/// Start a single Redis container shared across all tests.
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
                    let port =
                        container.get_host_port_ipv4(6379).await.expect("get port");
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

#[tokio::test]
async fn set_and_get() {
    let mut conn = conn().await;
    conn.set::<_, _, ()>("set_and_get_key", "hello").await.expect("SET");
    let value: Option<String> = conn.get("set_and_get_key").await.expect("GET");
    assert_eq!(value, Some("hello".to_string()));
}

#[tokio::test]
async fn get_missing_key_returns_none() {
    let mut conn = conn().await;
    let value: Option<String> = conn.get("no_such_key_abc123").await.expect("GET");
    assert_eq!(value, None);
}

#[tokio::test]
async fn del_removes_key() {
    let mut conn = conn().await;
    conn.set::<_, _, ()>("del_key", "bye").await.expect("SET");
    conn.del::<_, ()>("del_key").await.expect("DEL");
    let value: Option<String> = conn.get("del_key").await.expect("GET after DEL");
    assert_eq!(value, None);
}

#[tokio::test]
async fn incr_counter() {
    let mut conn = conn().await;
    let mut last = 0i64;
    for _ in 0..3 {
        last = conn.incr("incr_counter_key", 1i64).await.expect("INCR");
    }
    assert_eq!(last, 3);
}

#[tokio::test]
async fn conn_is_clone() {
    let mut conn = conn().await;
    let mut cloned = conn.clone();
    conn.set::<_, _, ()>("clone_key", "shared").await.expect("SET");
    let value: String = cloned.get("clone_key").await.expect("GET from clone");
    assert_eq!(value, "shared");
}

#[tokio::test]
async fn pipeline_sets_and_gets() {
    let mut conn = conn().await;

    redis::pipe()
        .set("pipe_key1", "alpha")
        .set("pipe_key2", "beta")
        .clone()
        .query_async::<()>(&mut conn)
        .await
        .expect("pipeline SET");

    let (a, b): (String, String) = redis::pipe()
        .get("pipe_key1")
        .get("pipe_key2")
        .clone()
        .query_async(&mut conn)
        .await
        .expect("pipeline GET");
    assert_eq!(a, "alpha");
    assert_eq!(b, "beta");
}

#[tokio::test]
async fn atomic_transaction() {
    let mut conn = conn().await;
    conn.set::<_, _, ()>("txn_counter", 0i64).await.expect("SET");

    let (count, expire_ok): (i64, i64) = redis::pipe()
        .atomic()
        .incr("txn_counter", 1i64)
        .expire("txn_counter", 3600i64)
        .clone()
        .query_async(&mut conn)
        .await
        .expect("transaction");

    assert_eq!(count, 1);
    assert_eq!(expire_ok, 1);
}
