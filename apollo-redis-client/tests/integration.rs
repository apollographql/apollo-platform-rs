use apollo_configuration::ConfigParser;
use apollo_configuration::expansion::MapVariables;
use apollo_opentelemetry_test::TelemetryContext;
use apollo_opentelemetry_test::assert_metric;
use apollo_opentelemetry_test::assert_span;
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis;
use apollo_redis_client::redis::AsyncTypedCommands as _;
use indoc::indoc;
use opentelemetry::trace::SpanKind;
use opentelemetry::trace::Status;
use std::collections::HashMap;
use std::time::Duration;
use testcontainers_modules::redis::REDIS_PORT;
use testcontainers_modules::redis::Redis;
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;
use testcontainers_modules::valkey::VALKEY_PORT;
use testcontainers_modules::valkey::Valkey;

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

error reason"#;

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_single_redis_server() -> Result<(), Box<dyn std::error::Error>> {
    let cx = TelemetryContext::new();

    let instance = Redis::default()
        .start()
        .await
        .map_err(|error| format!("{REDIS_SETUP_ERR}: {error}"))?;
    let host_ip = instance.get_host().await?;
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await?;

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()?
        .parse_yaml(indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
        "#})?;

    let client = RedisClient::new(config)?;

    let mut connection = client.get().await?;
    connection.client_id().await?;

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

    let values: (i64,) = redis::pipe()
        .set("pipeline:key", 67)
        .ignore()
        .get("pipeline:key")
        .query_async(&mut connection)
        .await?;
    assert_eq!(values, (67,));
    assert_metric!(
        cx,
        "db.client.operation.duration",
        count: 1,
        "db.operation.name" = "PIPELINE",
        "db.operation.batch.size" = 2,
        !"error.type",
    );
    assert_span!(
        cx,
        "PIPELINE",
        kind = SpanKind::Client,
        status = Status::Ok,
        "db.operation.batch.size" = 2,
        !"error.type",
    );

    // and connection telemetry once the connection is returned to the pool:
    drop(connection);
    assert_metric!(
        cx,
        "db.client.connection.use_time",
        "db.system.name" = "redis",
    );
    Ok(())
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_single_valkey_server() -> Result<(), Box<dyn std::error::Error>> {
    let cx = TelemetryContext::new();
    let instance = Valkey::default()
        .start()
        .await
        .map_err(|error| format!("{REDIS_SETUP_ERR}: {error}"))?;
    let host_ip = instance.get_host().await?;
    let host_port = instance.get_host_port_ipv4(VALKEY_PORT).await?;

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()?
        .parse_yaml(indoc! {r#"
            url: valkey://${env.HOST}:${env.PORT}
        "#})?;

    let client = RedisClient::new(config)?;

    let mut connection = client.get().await?;
    connection.client_id().await?;
    let values: (i64,) = redis::pipe()
        .set("pipeline:key", 67)
        .ignore()
        .get("pipeline:key")
        .query_async(&mut connection)
        .await?;
    assert_eq!(values, (67,));
    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.operation.name" = "PIPELINE",
        "db.operation.batch.size" = 2,
        !"error.type",
    );
    assert_span!(cx, "PIPELINE", status = Status::Ok, !"error.type");
    Ok(())
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_server_error() -> Result<(), Box<dyn std::error::Error>> {
    let cx = TelemetryContext::new();

    let instance = Redis::default()
        .start()
        .await
        .map_err(|error| format!("{REDIS_SETUP_ERR}: {error}"))?;
    let host_ip = instance.get_host().await?;
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await?;

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()?
        .parse_yaml(indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
        "#})?;

    let client = RedisClient::new(config)?;

    let mut connection = client.get().await?;

    // Check a command that causes a server error reports an error metric
    const CMD_LIST_KEY: &str = "cmd:list";
    connection.lpush(CMD_LIST_KEY, "a").await?;
    let Err(error) = connection.hget(CMD_LIST_KEY, "nonExistentKey").await else {
        return Err("command should return WRONGTYPE".into());
    };
    assert_eq!(error.kind(), redis::ErrorKind::Extension);
    assert_eq!(error.code(), Some("WRONGTYPE"));
    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.response.status_code" = "WRONGTYPE",
        "error.type" = "Extension",
    );

    // Check a pipeline that causes a server error reports an error metric
    const PIPELINE_LIST_KEY: &str = "pipeline:list";
    let Err(error) = redis::pipe()
        .lpush(PIPELINE_LIST_KEY, "a")
        .lpush(PIPELINE_LIST_KEY, "b")
        .lpush(PIPELINE_LIST_KEY, "c")
        .hget(PIPELINE_LIST_KEY, "nonExistentMember")
        .query_async::<((), (), (), Option<String>)>(&mut connection)
        .await
    else {
        return Err("pipeline should return WRONGTYPE".into());
    };
    assert_eq!(error.kind(), redis::ErrorKind::Extension);
    // redis-rs aggregates pipeline errors without retaining a single response code.
    assert_eq!(error.code(), None);
    assert!(error.to_string().contains("WRONGTYPE"));

    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.operation.batch.size" = 4, // 3 lpush + 1 hget
        "db.response.status_code" = "WRONGTYPE",
        "error.type" = "Extension",
    );

    assert_span!(
        cx,
        "PIPELINE",
        kind = SpanKind::Client,
        status = Status::Error { .. },
        "db.operation.batch.size" = 4,
        "db.response.status_code" = "WRONGTYPE",
        "error.type" = "Extension",
    );
    let (values, length): (Vec<String>, usize) = redis::pipe()
        .lrange(PIPELINE_LIST_KEY, 0, -1)
        .llen(PIPELINE_LIST_KEY)
        .query_async(&mut connection)
        .await?;
    assert_eq!(values, ["c", "b", "a"]);
    assert_eq!(length, 3);
    assert_metric!(cx,
        "db.client.operation.duration",
        count: 1,
        "db.operation.name" = "PIPELINE",
        "db.operation.batch.size" = 2,
        !"error.type",
    );
    Ok(())
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_pipeline_cancellation_and_reuse() -> Result<(), Box<dyn std::error::Error>> {
    for use_timeout in [false, true] {
        let cx = TelemetryContext::new();
        let instance = Redis::default()
            .start()
            .await
            .map_err(|error| format!("{REDIS_SETUP_ERR}: {error}"))?;
        let host_ip = instance.get_host().await?;
        let host_port = instance.get_host_port_ipv4(REDIS_PORT).await?;
        let pool_name = format!("{host_ip}:{host_port}/0");
        let variables = HashMap::from([
            ("HOST".to_string(), host_ip.to_string()),
            ("PORT".to_string(), host_port.to_string()),
        ]);
        let config: RedisConfig = ConfigParser::builder()
            .add_variables(MapVariables(variables))
            .build()?
            .parse_yaml(indoc! {r#"
                url: redis://${env.HOST}:${env.PORT}
                response_timeout: 30s
            "#})?;
        let client = RedisClient::new(config)?;
        let mut connection = client.get().await?;
        let connection_id = connection.client_id().await?;
        let mut observer = client.get().await?;
        let mut pipeline = redis::pipe();
        pipeline
            .set("pipeline:started", "sent")
            .ignore()
            .cmd("BLPOP")
            .arg("pipeline:wait")
            .arg(0u64);
        let mut future = Box::pin(pipeline.query_async::<Vec<redis::Value>>(&mut connection));

        // Wait for Redis to block on BLPOP before cancelling the caller.
        tokio::select! {
            result = &mut future => return Err(format!("pipeline completed before cancellation: {result:?}").into()),
            result = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    let clients: String = redis::cmd("INFO")
                        .arg("clients")
                        .query_async(&mut observer)
                        .await?;
                    if clients.lines().any(|line| line == "blocked_clients:1") {
                        return Ok::<_, redis::RedisError>(());
                    }
                    tokio::task::yield_now().await;
                }
            }) => result??,
        }

        if use_timeout {
            assert!(tokio::time::timeout(Duration::ZERO, future).await.is_err());
        } else {
            drop(future);
        }
        assert_metric!(cx,
            "db.client.operation.duration",
            count: 1,
            "db.client.connection.pool.name" = pool_name,
            "db.operation.name" = "PIPELINE",
            "db.operation.batch.size" = 2,
            "error.type" = "aborted",
        );
        assert_span!(cx, "PIPELINE", status = Status::Unset, !"error.type");

        observer.lpush("pipeline:wait", "release").await?;
        let mut recovery = redis::pipe();
        recovery.get("pipeline:started").get("pipeline:missing");
        let values: (Option<String>, Option<String>) = tokio::time::timeout(
            Duration::from_secs(5),
            recovery.query_async(&mut connection),
        )
        .await??;
        assert_eq!(values, (Some("sent".to_string()), None));
        assert_eq!(observer.llen("pipeline:wait").await?, 0);
        assert_eq!(connection.client_id().await?, connection_id);
        assert_metric!(cx,
            "db.client.operation.duration",
            count: 1,
            "db.client.connection.pool.name" = pool_name,
            "db.operation.name" = "PIPELINE GET",
            "db.operation.batch.size" = 2,
            !"error.type",
        );
        assert_span!(cx, "PIPELINE GET", status = Status::Ok, !"error.type");
    }
    Ok(())
}

#[tokio::test]
async fn test_connection_timeout() -> Result<(), Box<dyn std::error::Error>> {
    let cx = TelemetryContext::new();

    // Bind a local TCP listener that accepts TCP connections but never sends any data.
    // This causes the redis client to hang waiting for the server greeting, so the connection always times out.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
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
    let config: RedisConfig = ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()?
        .parse_yaml(indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
            connection_timeout: 1ns
        "#})?;

    let client = RedisClient::new(config)?;

    match client.get().await {
        Ok(_) => return Err("should have timed out while setting up connection".into()),
        Err(bb8::RunError::User(err)) => return Err(format!("expected timeout, got {err}").into()),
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
    Ok(())
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_response_timeout() -> Result<(), Box<dyn std::error::Error>> {
    let cx = TelemetryContext::new();

    let instance = Redis::default()
        .start()
        .await
        .map_err(|error| format!("{REDIS_SETUP_ERR}: {error}"))?;
    let host_ip = instance.get_host().await?;
    let host_port = instance.get_host_port_ipv4(REDIS_PORT).await?;

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = ConfigParser::builder()
        .add_variables(MapVariables(variables))
        .build()?
        .parse_yaml(indoc! {r#"
            url: redis://${env.HOST}:${env.PORT}
            response_timeout: 1ns
        "#})?;

    let client = RedisClient::new(config)?;

    let mut connection = client.get().await?;

    // BLPOP with timeout 0 blocks the server indefinitely until an element is pushed to the key.
    // This guarantees the client's response_timeout fires before the server ever responds.
    // We use the raw cmd API with an integer 0 because some servers reject float timeout values.
    match redis::cmd("BLPOP")
        .arg("noSuchKey")
        .arg(0u64)
        .query_async::<Option<(String, String)>>(&mut connection)
        .await
    {
        Ok(val) => {
            return Err(
                format!("should have timed out while waiting for response, got {val:?}").into(),
            );
        }
        Err(err) if err.is_timeout() => {}
        Err(err) => return Err(format!("expected timeout, got {err}").into()),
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
    Ok(())
}
