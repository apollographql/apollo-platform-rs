use apollo_client_redis::RedisClient;
use apollo_client_redis::config::RedisConfig;
use apollo_client_redis::redis::AsyncTypedCommands as _;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::parse_yaml;
use apollo_opentelemetry_test::TelemetryContext;
use apollo_opentelemetry_test::assert_metric;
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
        r#"
            url: redis://${env.HOST}:${env.PORT}
        "#,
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
async fn test_single_valkey_server() {
    let instance = Valkey::default().start().await.expect(REDIS_SETUP_ERR);
    let host_ip = instance.get_host().await.unwrap();
    let host_port = instance.get_host_port_ipv4(VALKEY_PORT).await.unwrap();

    let variables = HashMap::from([
        ("HOST".to_string(), host_ip.to_string()),
        ("PORT".to_string(), host_port.to_string()),
    ]);
    let config: RedisConfig = parse_yaml(
        r#"
            url: valkey://${env.HOST}:${env.PORT}
        "#,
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
