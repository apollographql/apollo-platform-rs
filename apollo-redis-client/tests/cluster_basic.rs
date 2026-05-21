use std::borrow::Cow;
use std::net::{IpAddr, TcpListener};
use std::time::Duration;

use apollo_configuration::{ParseYamlOptions, parse_yaml};
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis::AsyncTypedCommands as _;
use futures::future::join_all;
use testcontainers::core::{ContainerPort, ExecCommand, ExecResult, WaitFor};
use testcontainers::runners::AsyncRunner as _;
use testcontainers::{ContainerAsync, Image, ImageExt as _, TestcontainersError};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

const REDIS_PORT: u16 = 6379;
const REDIS_BUS_PORT: u16 = 16379;
const CLUSTER_NETWORK: &str = "host"; // "redis-cluster-test";

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

struct ClusterNode(String);

impl Image for ClusterNode {
    fn name(&self) -> &str {
        "redis"
    }

    fn tag(&self) -> &str {
        "7.2-alpine"
    }

    fn ready_conditions(&self) -> Vec<WaitFor> {
        vec![WaitFor::message_on_stdout("Ready to accept connections")]
    }

    fn cmd(&self) -> impl IntoIterator<Item = impl Into<Cow<'_, str>>> {
        vec![
            "redis-server",
            "--port",
            &self.0,
            "--cluster-enabled",
            "yes",
        ]
    }
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_redis_cluster() {
    let ports = (0..)
        .map(|_| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        })
        .filter(|port| port.checked_add(10_000).is_some())
        .take(6);

    let nodes: Vec<ContainerAsync<ClusterNode>> = join_all(ports.map(|port| {
        ClusterNode(port.to_string())
            .with_network(CLUSTER_NETWORK)
            .start()
    }))
    .await
    .into_iter()
    .map(|r| r.expect(REDIS_SETUP_ERR))
    .collect();
    println!("nodes set up");

    let mut cluster_cmd = vec![
        "redis-cli".to_string(),
        "--cluster".to_string(),
        "create".to_string(),
        "--cluster-replicas".to_string(),
        1.to_string(),
        "--cluster-yes".to_string(),
    ];
    for node in &nodes {
        cluster_cmd.push(format!("127.0.0.1:{}", node.image().0));
    }

    let mut create_result = nodes[0]
        .exec(ExecCommand::new(cluster_cmd))
        .await
        .expect("cluster create exec should succeed");
    println!("created cluster");

    let mut stdout = create_result.stdout().lines();
    while let Some(line) = stdout.next_line().await.unwrap() {
        println!("{line}");
    }

    let mut urls = vec![];
    for node in &nodes {
        urls.push(format!("redis://127.0.0.1:{}", node.image().0));
    }
    println!("urls: {urls:?}");

    let json = serde_json::json!({
        "cluster": { "urls": urls },
    });
    let config: RedisConfig = parse_yaml(
        &serde_json::to_string_pretty(&json).unwrap(),
        &ParseYamlOptions::default(),
    )
    .expect("config should parse");

    let client = RedisClient::new(config).expect("valid config");

    println!("connecting...");

    let mut conn = client.get().await.expect("should connect to cluster");

    println!("setting...");
    conn.set("key", "hello").await.expect("SET should succeed");

    println!("getting...");
    let val: Option<String> = conn.get("key").await.expect("GET should succeed");
    assert_eq!(val.as_deref(), Some("hello"));
}
