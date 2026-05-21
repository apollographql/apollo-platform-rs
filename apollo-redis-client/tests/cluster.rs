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
const CLUSTER_NETWORK: &str = "redis-cluster-test";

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

/// Given a Redis container image, configure the server to announce its cluster address as the
/// image's public IP and port.
async fn configure_cluster_node_announce<I: Image>(node: &ContainerAsync<I>) -> String {
    let hostname = node.get_host().await.unwrap().to_string();
    let host_port = node.get_host_port_ipv4(REDIS_PORT).await.unwrap();
    let host_bus_port = node.get_host_port_ipv4(REDIS_BUS_PORT).await.unwrap();

    let redis = redis::Client::open(format!("redis://{hostname}:{host_port}")).unwrap();
    let mut conn = redis.get_multiplexed_async_connection().await.unwrap();

    redis::cmd("CONFIG")
        .arg("SET")
        .arg("cluster-announce-ip")
        .arg("127.0.0.1")
        .arg("cluster-announce-hostname")
        .arg(&hostname)
        .arg("cluster-announce-port")
        .arg(host_port)
        .arg("cluster-announce-bus-port")
        .arg(host_bus_port)
        .exec_async(&mut conn)
        .await
        .unwrap();

    format!("redis://{hostname}:{host_port}")
}

async fn redis_cluster_state<I: Image>(node: &ContainerAsync<I>) {
    let host = node.get_host().await.unwrap();
    let host_port = node.get_host_port_ipv4(REDIS_PORT).await.unwrap();

    let redis = redis::Client::open(format!("redis://{host}:{host_port}")).unwrap();
    let mut conn = redis.get_multiplexed_async_connection().await.unwrap();

    let result: String = redis::cmd("CLUSTER")
        .arg("NODES")
        .query_async(&mut conn)
        .await
        .unwrap();

    println!("Current CLUSTER NODES result:\n{result}");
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

    // Start 6 nodes: 3 masters + 3 replicas (minimum required by Redis Cluster)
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

    // Form the cluster from inside the first container using bridge IPs (intra-Docker routing)
    let internal_ips: Vec<IpAddr> = join_all(nodes.iter().map(|n| n.get_bridge_ip_address()))
        .await
        .into_iter()
        .map(|r| r.unwrap())
        .collect();
    println!("internal_ips: {internal_ips:?}");

    let mut cluster_cmd = vec![
        "redis-cli".to_string(),
        "--cluster".to_string(),
        "create".to_string(),
        "--cluster-replicas".to_string(),
        1.to_string(),
        "--cluster-yes".to_string(),
    ];
    for ip in internal_ips {
        cluster_cmd.push(format!("{ip}:{REDIS_PORT}"));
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

    // let stdout = String::from_utf8(create_result.stdout_to_vec().await.unwrap()).unwrap();
    // print!("{stdout}");
    // assert!(
    //     stdout.contains("[OK] All 16384 slots covered"),
    //     "cluster formation failed:\n{stdout}"
    // );

    let mut urls = vec![];
    for node in &nodes {
        urls.push(configure_cluster_node_announce(node).await);
    }
    println!("urls: {urls:?}");

    for _ in 0..60 {
        redis_cluster_state(&nodes[0]).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    // Connect via the cluster client using host-mapped ports
    let config: RedisConfig = parse_yaml(
        &format!("cluster:\n  urls: [{}]", urls.join(", ")),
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
