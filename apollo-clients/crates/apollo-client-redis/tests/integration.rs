use apollo_client_redis::RedisClient;
use apollo_client_redis::config::RedisConfig;
use apollo_client_redis::redis;
use apollo_client_redis::redis::AsyncTypedCommands as _;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::parse_yaml;
use apollo_opentelemetry_test::TelemetryContext;
use apollo_opentelemetry_test::assert_metric;
use apollo_opentelemetry_test::assert_span;
use indoc::indoc;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::Status;
use std::collections::HashMap;
use testcontainers_modules::redis::REDIS_PORT;
use testcontainers_modules::redis::Redis;
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;
use testcontainers_modules::valkey::VALKEY_PORT;
use testcontainers_modules::valkey::Valkey;

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_single_redis_server() {
    let cx = TelemetryContext::new();

    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
        "#},
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    let mut connection = client.get().await.expect("should have a connection");
    connection
        .client_id()
        .await
        .expect("should be able to talk to the server");

    // Check that we have...
    // pool telemetry:
    assert_metric!(cx,
        "db.client.connection.count",
        value: 1,
        "db.client.connection.state" = "used",
    );
    // operation telemetry:
    assert_metric!(
        cx,
        "db.client.operation.duration",
        "db.operation.name" = "CLIENT",
        "server.address" = host_ip.to_string(),
        "server.port" = i64::from(host_port),
    );
    // and connection telemetry once the connection is returned to the pool:
    drop(connection);
    assert_metric!(
        cx,
        "db.client.connection.use_time",
        "db.system.name" = "redis",
    );
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_single_valkey_server() {
    let instance = Valkey::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(VALKEY_PORT).await.unwrap();

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        indoc! {r#"
            url: valkey://${env.HOST}:${env.PORT}
        "#},
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    let mut connection = client.get().await.expect("should have a connection");
    connection
        .client_id()
        .await
        .expect("should be able to talk to the server");
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_server_error() {
    let cx = TelemetryContext::new();

    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
        "#},
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    let mut connection = client.get().await.expect("should have a connection");

    // Check a command that causes a server error reports an error metric
    const CMD_LIST_KEY: &str = "cmd:list";
    connection
        .lpush(CMD_LIST_KEY, "a")
        .await
        .expect("should initialize a list");
    connection
        .hget(CMD_LIST_KEY, "nonExistentKey")
        .await
        .expect_err("should return err");
    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.response.status_code" = "WRONGTYPE",
    );

    // Check a pipeline that causes a server error reports an error metric
    const PIPELINE_LIST_KEY: &str = "pipeline:list";
    redis::pipe()
        .lpush(PIPELINE_LIST_KEY, "a")
        .lpush(PIPELINE_LIST_KEY, "b")
        .lpush(PIPELINE_LIST_KEY, "c")
        .hget(PIPELINE_LIST_KEY, "nonExistentMember")
        .query_async::<((), (), (), Option<String>)>(&mut connection)
        .await
        .expect_err("should return err");

    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.operation.batch.size" = 4, // 3 lpush + 1 hget
        "db.response.status_code" = "WRONGTYPE",
    );

    assert_span!(
        cx,
        "PIPELINE",
        kind = SpanKind::Client,
        status = Status::Error { .. },
        "db.operation.batch.size" = 4,
        "db.response.status_code" = "WRONGTYPE",
    );
}

#[tokio::test]
async fn test_connection_timeout() {
    let cx = TelemetryContext::new();

    // Bind a local TCP listener that accepts TCP connections (the kernel completes the 3-way
    // handshake) but never sends any data. This causes the redis client to hang waiting for the
    // server greeting, so the connection always times out at the redis protocol level regardless
    // of how fast the underlying TCP is — eliminating the race that made this test flaky.
    //
    // TODO: Split `connection_timeout` into separate bb8 pool and redis-level timeouts
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("failed to bind test listener");
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            held.push(stream); // accepted but never written to
        }
    });

    let variables = HashMap::from([
        ("HOST".to_string(), addr.ip().to_string()),
        ("PORT".to_string(), addr.port().to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
            connection_timeout: 1ns
        "#},
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    match client.get().await {
        Ok(_) => panic!("should have timed out while setting up connection"),
        Err(bb8::RunError::User(err)) => panic!("expected timeout, got {err}"),
        Err(bb8::RunError::TimedOut) => {}
    }

    // bb8 creates connections in a background tokio::spawn task. The create_time metric is
    // recorded when that background task completes (with a timeout), not when pool.get() returns.
    cx.wait_for_metric(
        "db.client.connection.create_time",
        std::time::Duration::from_secs(5),
    )
    .await;

    assert_metric!(cx,
        "db.client.connection.create_time",
        count: 1,
        "error.type" = "Timeout",
    );
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_response_timeout() {
    let cx = TelemetryContext::new();

    let instance = Redis::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await.unwrap();

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
            response_timeout: 1ns
        "#},
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    let mut connection = client.get().await.expect("should have a connection");

    // BLPOP with timeout 0 blocks the server indefinitely until an element is pushed to the key.
    // This guarantees the client's response_timeout fires before the server ever responds.
    // We use the raw cmd API with an integer 0 because some servers reject float timeout values.
    match redis::cmd("BLPOP")
        .arg("noSuchKey")
        .arg(0u64)
        .query_async::<Option<(String, String)>>(&mut connection)
        .await
    {
        Ok(val) => panic!("should have timed out while waiting for response, got {val:?}"),
        Err(err) if err.is_timeout() => {}
        Err(err) => panic!("expected timeout, got {err}"),
    }

    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "error.type" = "Timeout",
    );
    assert_span!(cx,
        "BLPOP",
        status = Status::Error { description } if description == "timed out",
        "error.type" = "Timeout",
    );
}
