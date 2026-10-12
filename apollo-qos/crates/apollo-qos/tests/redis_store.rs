//! The Redis check service and the redis-rs script runner against real Redis servers.

use apollo_qos::rate_limit::Decision;
use apollo_qos::rate_limit::config::Mode;
use apollo_qos::rate_limit::config::RateConfig;
use apollo_qos::rate_limit::store::ClientKey;
use apollo_qos::rate_limit::store::LimitCheck;
use apollo_qos::rate_limit::store::Namespace;
use apollo_qos::rate_limit::store::ProtocolError;
use apollo_qos::rate_limit::store::ScopedLimitName;
use apollo_qos::rate_limit::store::StoreError;
use apollo_qos::rate_limit::store::redis::RedisGlobalCheck;
use apollo_qos::rate_limit::store::redis::RedisRsScriptRunner;
use apollo_qos::rate_limit::store::redis::RunnerError;
use apollo_qos::rate_limit::store::redis::conformance;
use apollo_qos::rate_limit::store::redis::conformance::RedisAdmin;
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis;
use indoc::indoc;
use std::time::Duration;
use testcontainers_modules::redis::REDIS_PORT;
use testcontainers_modules::redis::Redis;
use testcontainers_modules::testcontainers::ContainerAsync;
use testcontainers_modules::testcontainers::GenericImage;
use testcontainers_modules::testcontainers::ImageExt as _;
use testcontainers_modules::testcontainers::core::IntoContainerPort as _;
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;
use tower::ServiceExt as _;

mod common;
use common::parse_config_with_vars;

const SETUP_ERR: &str = r#"Could not start a Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

/// Ports of the Redis Cluster container's primaries and replicas. Cluster nodes announce these
/// ports, so they are mapped to the same host ports. They avoid the usual 7000 range, which macOS
/// uses for AirPlay.
const CLUSTER_PORTS: std::ops::Range<u16> = 30000..30006;
const CLUSTER_PRIMARIES: std::ops::Range<u16> = 30000..30003;

/// Start a Redis server, returning its client configuration and URL.
async fn start_single() -> (ContainerAsync<Redis>, RedisConfig, String) {
    // Pausing only writes needs Redis 6.2 or later.
    let container = Redis::default()
        .with_tag("7.2")
        .start()
        .await
        .expect(SETUP_ERR);
    let host = container.get_host().await.unwrap().to_string();
    let port = container.get_host_port_ipv4(REDIS_PORT).await.unwrap();
    let config: RedisConfig = parse_config_with_vars(
        indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
            response_timeout: 200ms
        "#},
        &[("HOST", &host), ("PORT", &port.to_string())],
    )
    .expect("valid Redis configuration");
    (container, config, format!("redis://{host}:{port}"))
}

async fn start_cluster() -> (ContainerAsync<GenericImage>, RedisConfig) {
    let mut image = GenericImage::new("grokzen/redis-cluster", "7.0.10")
        .with_env_var("IP", "127.0.0.1")
        .with_env_var("INITIAL_PORT", CLUSTER_PORTS.start.to_string())
        .with_platform("linux/amd64");
    for port in CLUSTER_PORTS {
        image = image.with_mapped_port(port, port.tcp());
    }
    let container = image.start().await.expect(SETUP_ERR);

    // The nodes take a few seconds to agree on the slot assignment.
    let node = redis::Client::open(format!("redis://127.0.0.1:{}", CLUSTER_PORTS.start)).unwrap();
    let mut ready = false;
    for _ in 0..120 {
        if let Ok(mut connection) = node.get_multiplexed_async_connection().await {
            let info: redis::RedisResult<String> = redis::cmd("CLUSTER")
                .arg("INFO")
                .query_async(&mut connection)
                .await;
            if info.is_ok_and(|info| info.contains("cluster_state:ok")) {
                ready = true;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    assert!(ready, "the Redis Cluster did not become ready");

    let config: RedisConfig = parse_config_with_vars(
        indoc! {r#"
            cluster:
              urls:
                - redis://127.0.0.1:${env.PORT}
              read_routing_strategy: primary
            response_timeout: 2s
            # The cluster image runs under emulation on some hosts, where connecting is slow.
            connection_timeout: 10s
        "#},
        &[("PORT", &CLUSTER_PORTS.start.to_string())],
    )
    .expect("valid Redis configuration");
    (container, config)
}

/// Direct access to the Redis under test, through its own client.
struct Admin(RedisClient);

impl RedisAdmin for Admin {
    async fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut connection = self.0.get().await.unwrap();
        redis::cmd("GET")
            .arg(key)
            .query_async(&mut connection)
            .await
            .unwrap()
    }
}

impl Admin {
    /// Store a hash at `key`, a type that GET rejects with WRONGTYPE.
    async fn set_hash(&self, key: &str) {
        let mut connection = self.0.get().await.unwrap();
        redis::cmd("HSET")
            .arg(key)
            .arg("field")
            .arg("value")
            .exec_async(&mut connection)
            .await
            .unwrap();
    }
}

fn runner(config: &RedisConfig) -> RedisRsScriptRunner {
    let client = RedisClient::new_at_most_once(config.clone()).unwrap();
    RedisRsScriptRunner::new(client).unwrap()
}

fn check(max: u32, per: Duration, key: &str) -> LimitCheck {
    named_check("replay", max, per, key)
}

fn named_check(name: &str, max: u32, per: Duration, key: &str) -> LimitCheck {
    LimitCheck::new(
        Mode::Enforce,
        ScopedLimitName::new(name).unwrap(),
        None,
        RateConfig::new(max, per).unwrap(),
        &ClientKey::new(key.to_string()).unwrap(),
    )
    .unwrap()
}

/// Pause writes, including scripts, on each primary so that the next script call times out.
async fn pause_writes(primaries: &[String], duration: Duration) {
    for url in primaries {
        let mut connection = redis::Client::open(url.as_str())
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap();
        redis::cmd("CLIENT")
            .arg("PAUSE")
            .arg(duration.as_millis() as u64)
            .arg("WRITE")
            .exec_async(&mut connection)
            .await
            .unwrap();
    }
}

/// A script call that times out while Redis is paused runs at most once: after the pause, a
/// budget of two has spent exactly one unit, not two.
async fn timed_out_scripts_are_not_resent(
    config: &RedisConfig,
    primaries: &[String],
    namespace: &Namespace,
) {
    let service = RedisGlobalCheck::new(runner(config), namespace.clone());
    let check = check(2, Duration::from_secs(3600), "timed-out");

    pause_writes(primaries, Duration::from_secs(3)).await;
    let results = service.clone().oneshot(vec![check.clone()]).await.unwrap();
    assert!(
        matches!(results[0], Err(StoreError::Request(_))),
        "the paused call fails"
    );
    tokio::time::sleep(Duration::from_secs(4)).await;

    let results = service.oneshot(vec![check]).await.unwrap();
    let Ok(decision) = results[0] else {
        panic!("the store answers after the pause: {:?}", results[0]);
    };
    assert!(decision.is_admitted(), "the timed-out call was not resent");
    assert_eq!(decision.quota().remaining, 0, "the timed-out call ran once");
}

/// A cancelled check is not resent later: after the pause, the budget has spent at most one
/// unit.
async fn cancelled_scripts_are_not_resent(
    config: &RedisConfig,
    primaries: &[String],
    namespace: &Namespace,
) {
    let service = RedisGlobalCheck::new(runner(config), namespace.clone());
    let check = check(2, Duration::from_secs(3600), "cancelled");

    pause_writes(primaries, Duration::from_secs(2)).await;
    let cancelled = tokio::time::timeout(
        Duration::from_millis(100),
        service.clone().oneshot(vec![check.clone()]),
    )
    .await;
    assert!(
        cancelled.is_err(),
        "the call is cancelled while Redis is paused"
    );
    tokio::time::sleep(Duration::from_secs(3)).await;

    let results = service.oneshot(vec![check]).await.unwrap();
    assert!(
        matches!(results[0], Ok(Decision::Admitted { .. })),
        "the cancelled call spent at most one unit: {:?}",
        results[0]
    );
}

/// A key holding another type fails only its own check, even after an earlier check in the same
/// script call has written its state. Both checks share a client key, so they share a call on
/// Cluster too.
async fn a_key_holding_another_type_fails_only_its_own_check(
    config: &RedisConfig,
    admin: &Admin,
    namespace: &Namespace,
) {
    let service = RedisGlobalCheck::new(runner(config), namespace.clone());
    let healthy = named_check("healthy", 5, Duration::from_secs(60), "wrong-type");
    let hash = named_check("hash", 5, Duration::from_secs(60), "wrong-type");
    admin.set_hash(&hash.key().to_redis_key(namespace)).await;

    let results = service.oneshot(vec![healthy, hash]).await.unwrap();
    assert!(
        matches!(results[0], Ok(Decision::Admitted { .. })),
        "the healthy check is answered: {:?}",
        results[0]
    );
    assert!(
        matches!(
            results[1],
            Err(StoreError::Protocol(ProtocolError::StoredState))
        ),
        "the hash fails its own check: {:?}",
        results[1]
    );
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn single_server() {
    let (_container, config, url) = start_single().await;
    let namespace = Namespace::new("conformance").unwrap();
    let admin = Admin(RedisClient::new(config.clone()).unwrap());
    conformance::run_all(|| runner(&config), &admin, &namespace, false).await;

    let service = RedisGlobalCheck::new(runner(&config), namespace.clone());
    let check = check(3, Duration::from_secs(3600), "script-recovery");
    let results = service.clone().oneshot(vec![check.clone()]).await.unwrap();
    let decision = results[0].as_ref().unwrap();
    assert!(decision.is_admitted());
    assert_eq!(decision.quota().remaining, 2);

    for remaining in [1, 0] {
        let mut connection = redis::Client::open(url.as_str())
            .unwrap()
            .get_multiplexed_async_connection()
            .await
            .unwrap();
        redis::cmd("SCRIPT")
            .arg("FLUSH")
            .arg("SYNC")
            .exec_async(&mut connection)
            .await
            .unwrap();
        let results = service.clone().oneshot(vec![check.clone()]).await.unwrap();
        let decision = results[0].as_ref().unwrap();
        assert!(decision.is_admitted());
        assert_eq!(decision.quota().remaining, remaining);
    }
    let results = service.oneshot(vec![check]).await.unwrap();
    assert!(!results[0].as_ref().unwrap().is_admitted());

    a_key_holding_another_type_fails_only_its_own_check(&config, &admin, &namespace).await;
    timed_out_scripts_are_not_resent(&config, std::slice::from_ref(&url), &namespace).await;
    cancelled_scripts_are_not_resent(&config, &[url], &namespace).await;
}

#[tokio::test]
#[cfg_attr(ci, ignore = "the Redis Cluster image needs fixed host ports")]
async fn cluster() {
    let (_container, config) = start_cluster().await;
    let namespace = Namespace::new("conformance").unwrap();
    let admin = Admin(RedisClient::new(config.clone()).unwrap());
    conformance::run_all(|| runner(&config), &admin, &namespace, true).await;

    let service = RedisGlobalCheck::new(runner(&config), namespace.clone());
    let check = check(3, Duration::from_secs(3600), "script-recovery");
    let results = service.clone().oneshot(vec![check.clone()]).await.unwrap();
    let decision = results[0].as_ref().unwrap();
    assert!(decision.is_admitted());
    assert_eq!(decision.quota().remaining, 2);

    for remaining in [1, 0] {
        for port in CLUSTER_PRIMARIES {
            let url = format!("redis://127.0.0.1:{port}");
            let mut connection = redis::Client::open(url.as_str())
                .unwrap()
                .get_multiplexed_async_connection()
                .await
                .unwrap();
            redis::cmd("SCRIPT")
                .arg("FLUSH")
                .arg("SYNC")
                .exec_async(&mut connection)
                .await
                .unwrap();
        }
        let results = service.clone().oneshot(vec![check.clone()]).await.unwrap();
        let decision = results[0].as_ref().unwrap();
        assert!(decision.is_admitted());
        assert_eq!(decision.quota().remaining, remaining);
    }
    let results = service.oneshot(vec![check]).await.unwrap();
    assert!(!results[0].as_ref().unwrap().is_admitted());

    a_key_holding_another_type_fails_only_its_own_check(&config, &admin, &namespace).await;

    let primaries: Vec<String> = CLUSTER_PRIMARIES
        .map(|port| format!("redis://127.0.0.1:{port}"))
        .collect();
    timed_out_scripts_are_not_resent(&config, &primaries, &namespace).await;
    cancelled_scripts_are_not_resent(&config, &primaries, &namespace).await;
}

#[tokio::test]
async fn cluster_clients_that_resend_commands_are_refused() {
    let config: RedisConfig =
        parse_config_with_vars("cluster: { urls: [redis://127.0.0.1:30000] }", &[])
            .expect("valid Redis configuration");
    let client = RedisClient::new(config).unwrap();
    assert_eq!(
        RedisRsScriptRunner::new(client).err(),
        Some(RunnerError::ResendingClient)
    );
}
