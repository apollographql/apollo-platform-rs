use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use apollo_cache_redis::{
    BuildError, RedisCacheConfig, ServiceBuilderExt as _, key_extractors, value_encoders,
};
use apollo_configuration::{ConfigParser, expansion::MapVariables};
use apollo_opentelemetry_test::{TelemetryContext, assert_metric};
use indoc::indoc;
use miette::Diagnostic as _;
use testcontainers_modules::redis::{REDIS_PORT, Redis};
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;
use tower::{Service as _, ServiceBuilder, ServiceExt as _};

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

fn parse_config(yaml: &str, vars: &[(&str, &str)]) -> RedisCacheConfig {
    let variables = vars
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect::<HashMap<_, _>>();
    ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .expect("config should parse")
}

/// Builds a [`ServiceBuilder`] stack backed by a real Redis cache for the given cache name and URL.
async fn build_svc(
    cache_name: &str,
    redis_url: &str,
) -> (
    impl tower::Service<u32, Response = String, Error = Infallible, Future: Send>,
    Arc<AtomicU32>,
) {
    let config = parse_config(
        indoc! {r#"
            name: ${env.NAME}
            ttl: 1m
            redis:
              url: ${env.URL}
              pool: { max_size: 1, min_idle: 1 }
        "#},
        &[("NAME", cache_name), ("URL", redis_url)],
    );
    let cache = config.build().await.expect("build should succeed");
    let calls = Arc::new(AtomicU32::new(0));
    let calls_clone = Arc::clone(&calls);
    let svc = ServiceBuilder::new()
        .cache_in_redis(
            cache_name,
            cache,
            key_extractors::serialize_sha3,
            value_encoders::json_encode,
            value_encoders::json_decode,
        )
        .service(tower::service_fn(move |req: u32| {
            calls_clone.fetch_add(1, Ordering::Relaxed);
            async move { Ok::<String, Infallible>(req.to_string()) }
        }));
    (svc, calls)
}

// ── build tests ──────────────────────────────────────────────────────────────

#[test]
fn expanded_redis_bounds_are_validated() -> Result<(), Box<dyn std::error::Error>> {
    for (connection_timeout, response_timeout, min_idle, message) in [
        (
            "0ns",
            "1s",
            "1",
            Some("connection_timeout must be greater than zero"),
        ),
        (
            "1s",
            "0ms",
            "1",
            Some("response_timeout must be greater than zero"),
        ),
        (
            "1s",
            "1s",
            "2",
            Some("min_idle must be less than or equal to max_size"),
        ),
        ("1ns", "1ns", "1", None),
    ] {
        let parser = ConfigParser::<RedisCacheConfig>::builder()
            .add_variables(MapVariables(HashMap::from([
                (
                    "CONNECTION_TIMEOUT".to_owned(),
                    connection_timeout.to_owned(),
                ),
                ("RESPONSE_TIMEOUT".to_owned(), response_timeout.to_owned()),
                ("MAX_SIZE".to_owned(), "1".to_owned()),
                ("MIN_IDLE".to_owned(), min_idle.to_owned()),
            ])))
            .build()?;
        for yaml in [
            indoc! {r#"
                name: bounds
                redis:
                  url: redis://localhost:6379
                  connection_timeout: ${env.CONNECTION_TIMEOUT}
                  response_timeout: ${env.RESPONSE_TIMEOUT}
                  pool:
                    max_size: ${env.MAX_SIZE}
                    min_idle: ${env.MIN_IDLE}
            "#},
            indoc! {r#"
                name: bounds
                redis:
                  cluster: { urls: [redis://localhost:6379] }
                  connection_timeout: ${env.CONNECTION_TIMEOUT}
                  response_timeout: ${env.RESPONSE_TIMEOUT}
                  pool:
                    max_size: ${env.MAX_SIZE}
                    min_idle: ${env.MIN_IDLE}
            "#},
        ] {
            let result = parser.parse_yaml(yaml);
            if let Some(message) = message {
                let error = result
                    .err()
                    .ok_or("expanded invalid bounds were accepted")?;
                let apollo_configuration::ConfigError::ValidationError(errors) = error else {
                    return Err("expected a validation error after expansion".into());
                };
                let mut related = errors.related().ok_or("missing field diagnostic")?;
                let diagnostic = related.next().ok_or("missing field diagnostic")?;
                assert_eq!(diagnostic.to_string(), message);
                assert!(related.next().is_none());
            } else {
                result?;
            }
        }
    }
    Ok(())
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn build_with_required_to_start_true_succeeds() {
    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();

    let config = parse_config(
        indoc! {r#"
            name: test_cache
            ttl: 1m
            required_to_start: true
            redis:
              url: redis://${env.HOST}:${env.PORT}
        "#},
        &[
            ("HOST", &host_ip.to_string()),
            ("PORT", &host_port.to_string()),
        ],
    );

    config
        .build()
        .await
        .expect("build should succeed when Redis is reachable");
}

#[tokio::test]
async fn build_with_required_to_start_false_succeeds_when_redis_unreachable() {
    // required_to_start defaults to false, so build() does not probe Redis and
    // succeeds even when the URL points at nothing.
    let config = parse_config(
        indoc! {r#"
            name: test_cache
            ttl: 1m
            redis:
              url: redis://127.0.0.1:1
        "#},
        &[],
    );

    config.build().await.expect(
        "build should succeed when required_to_start is false, regardless of Redis availability",
    );
}

#[tokio::test]
async fn build_with_required_to_start_true_fails_when_redis_unreachable() {
    // Port 1 on localhost is a system port that refuses connections.
    // A short connection timeout bounds the wait time.
    let config = parse_config(
        indoc! {r#"
            name: test_cache
            ttl: 1m
            required_to_start: true
            redis:
              url: redis://127.0.0.1:1
              connection_timeout: 500ms
        "#},
        &[],
    );

    assert!(
        matches!(config.build().await, Err(BuildError::Unreachable { .. })),
        "expected BuildError::Unreachable when Redis is unreachable and required_to_start is true"
    );
}

// ── layer tests ───────────────────────────────────────────────────────────────

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn cache_miss_calls_inner_hit_returns_cached_value() {
    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();
    let url = format!("redis://{}:{}", host_ip, host_port);

    let (mut svc, calls) = build_svc("hit_miss_cache", &url).await;

    // First call — cache miss, inner is invoked.
    let r1 = svc.ready().await.unwrap().call(42u32).await.unwrap();
    assert_eq!(r1, "42");
    assert_eq!(calls.load(Ordering::Relaxed), 1, "inner called on miss");

    // Second call with the same request — cache hit, inner is not invoked again.
    let r2 = svc.ready().await.unwrap().call(42u32).await.unwrap();
    assert_eq!(r2, "42");
    assert_eq!(calls.load(Ordering::Relaxed), 1, "inner not called on hit");

    // Different request — cache miss, inner is invoked again.
    let r3 = svc.ready().await.unwrap().call(99u32).await.unwrap();
    assert_eq!(r3, "99");
    assert_eq!(calls.load(Ordering::Relaxed), 2, "inner called for new key");
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn namespaced_caches_do_not_share_entries() {
    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();
    let url = format!("redis://{}:{}", host_ip, host_port);

    let (mut svc_a, calls_a) = build_svc("cache_a", &url).await;
    let (mut svc_b, calls_b) = build_svc("cache_b", &url).await;

    // Populate cache_a with request 7.
    svc_a.ready().await.unwrap().call(7u32).await.unwrap();
    assert_eq!(calls_a.load(Ordering::Relaxed), 1);

    // cache_b uses a different key prefix so it must miss on the same request.
    svc_b.ready().await.unwrap().call(7u32).await.unwrap();
    assert_eq!(
        calls_b.load(Ordering::Relaxed),
        1,
        "cache_b must not reuse cache_a's entries"
    );
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn cache_lookup_emits_hit_and_miss_metrics() {
    let cx = TelemetryContext::new();

    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();
    let url = format!("redis://{}:{}", host_ip, host_port);

    let (mut svc, _calls) = build_svc("telemetry_cache", &url).await;

    svc.ready().await.unwrap().call(1u32).await.unwrap(); // miss
    svc.ready().await.unwrap().call(1u32).await.unwrap(); // hit

    assert_metric!(cx,
        "apollo.platform.cache.lookup.duration",
        count: 1,
        "cache.type" = "redis",
        "cache.name" = "telemetry_cache",
        "cache.status" = "miss",
    );
    assert_metric!(cx,
        "apollo.platform.cache.lookup.duration",
        count: 1,
        "cache.type" = "redis",
        "cache.name" = "telemetry_cache",
        "cache.status" = "hit",
    );
}
