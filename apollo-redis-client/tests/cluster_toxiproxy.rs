use std::borrow::Cow;
use std::net::TcpListener;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use apollo_configuration::{ParseYamlOptions, parse_yaml};
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis::AsyncTypedCommands as _;
use apollo_testcontainers_toxiproxy::{TOXIPROXY_MANAGEMENT_PORT, Toxiproxy};
use futures::future::join_all;
use redis::RedisResult;
use testcontainers::core::logs::LogFrame;
use testcontainers::core::logs::consumer::LogConsumer;
use testcontainers::core::{ContainerPort, ExecCommand, WaitFor};
use testcontainers::runners::AsyncRunner as _;
use testcontainers::{ContainerAsync, Image, ImageExt as _};
use tokio::io::AsyncBufReadExt;

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

/// 3 primaries + 3 replicas is the minimum supported by Redis
const NUM_NODES: usize = 6;

#[derive(Debug)]
struct ClusterNode {
    client_port: String,
    bus_port: String,
}

impl ClusterNode {
    fn new(client_port: u16, bus_port: u16) -> Self {
        Self {
            client_port: client_port.to_string(),
            bus_port: bus_port.to_string(),
        }
    }
}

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
            "--bind",
            "0.0.0.0",
            "--port",
            &self.client_port,
            "--cluster-enabled",
            "yes",
            "--cluster-port",
            &self.bus_port,
        ]
    }
}

/// Returns `n` free ports. Note it's not guaranteed that the ports remain free until the caller
/// uses them, so tests using this will be flaky.
fn allocate_ports(n: usize) -> Vec<u16> {
    let mut listeners = Vec::with_capacity(n);
    let mut ports: Vec<u16> = Vec::with_capacity(n);
    while ports.len() < n {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        if !ports.contains(&port) {
            ports.push(port);
            listeners.push(listener);
        }
    }
    ports
}

fn unique_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    format!(
        "{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

struct PrintlnConsumer;
impl LogConsumer for PrintlnConsumer {
    fn accept<'a>(&'a self, record: &'a LogFrame) -> futures::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            match record {
                LogFrame::StdOut(bytes) => {
                    println!("{}", String::from_utf8_lossy(bytes));
                }
                LogFrame::StdErr(bytes) => {
                    eprintln!("{}", String::from_utf8_lossy(bytes));
                }
            }
        })
    }
}

async fn wait_for_cluster_node_state_ok(url: &str) {
    let client = redis::Client::open(url).unwrap();
    let mut conn = client.get_multiplexed_async_connection().await.unwrap();
    loop {
        let info: String = redis::cmd("CLUSTER")
            .arg("INFO")
            .query_async(&mut conn)
            .await
            .expect("CLUSTER INFO");
        if info.contains("cluster_state:ok") {
            return;
        }
    }
}

/// Poll every cluster node's `CLUSTER INFO` until they all report
/// `cluster_state:ok`. Cluster-create returns when the bootstrap node sees
/// agreement, but each node still needs to learn the slot map via gossip
/// (which traverses the proxies here, so it's slower than direct contact).
async fn wait_for_whole_cluster_state_ok(urls: Vec<String>) {
    join_all(
        urls.into_iter()
            .map(async |url| wait_for_cluster_node_state_ok(&url).await),
    )
    .await;
}

/// Given a Redis container image, configure the server to announce its cluster address as the
/// image's public IP and port.
async fn configure_cluster_node_announce(
    redis_port: u16,
    [announce_port, announce_bus_port]: &[u16; 2],
) -> RedisResult<String> {
    eprintln!("connect to redis://127.0.0.1:{redis_port}");
    let redis = redis::Client::open(format!("redis://127.0.0.1:{redis_port}"))?;
    let mut conn = redis.get_multiplexed_async_connection().await?;

    redis::cmd("CONFIG")
        .arg("SET")
        .arg("cluster-announce-port")
        .arg(announce_port)
        .arg("cluster-announce-bus-port")
        .arg(announce_bus_port)
        .exec_async(&mut conn)
        .await?;

    Ok(format!("127.0.0.1:{announce_port}"))
}

/// Run a Redis cluster inside a Docker network.
///
/// Redis Cluster doesn't support host and port remapping. To use Redis Cluster in Docker, the
/// socket addresses that the client uses (from outside Docker) must be the same as the addresses
/// that the server nodes use (from inside Docker). To achieve this we map all ports to themselves
/// on an "anchor" node and use the `container:anchor_name` network to bind all other nodes to the
/// same network. The server nodes can then use 127.0.0.1:<port> to talk to each other!
#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_redis_cluster_toxiproxy() {
    // client + bus port per node
    let ports = allocate_ports(NUM_NODES * 2);
    let proxy_ports = allocate_ports(NUM_NODES * 2);

    let (pairs, _rest) = ports.as_chunks::<2>();
    let (proxy_pairs, _rest) = proxy_ports.as_chunks::<2>();

    // Start the anchor node, which owns the network namespace and publishes
    // every node's client and bus ports to the host with identity mapping.
    let anchor_name = format!("redis-cluster-anchor-{}", unique_id());
    let netns = format!("container:{anchor_name}");

    let (anchor_ports, joiner_ports) = pairs.split_first().unwrap();

    let mut anchor_req =
        ClusterNode::new(anchor_ports[0], anchor_ports[1]).with_container_name(&anchor_name);
    for &[client, bus] in pairs.iter().chain(proxy_pairs.iter()) {
        anchor_req = anchor_req
            .with_mapped_port(client, ContainerPort::Tcp(client))
            .with_mapped_port(bus, ContainerPort::Tcp(bus));
    }
    anchor_req = anchor_req.with_mapped_port(
        TOXIPROXY_MANAGEMENT_PORT,
        ContainerPort::Tcp(TOXIPROXY_MANAGEMENT_PORT),
    );
    let anchor = anchor_req.start().await.expect(REDIS_SETUP_ERR);
    println!("anchor started: {anchor_name}");

    // Start the remaining nodes, each joining the anchor's network.
    let _joiners: Vec<ContainerAsync<ClusterNode>> = join_all(
        joiner_ports
            .iter()
            .map(|&[client, bus]| ClusterNode::new(client, bus).with_network(&netns).start()),
    )
    .await
    .into_iter()
    .map(|r| r.expect(REDIS_SETUP_ERR))
    .collect();
    println!("joiners started");

    // Start Toxiproxy in the shared netns. It listens on 127.0.0.1 alongside
    // every redis node; the anchor publishes the proxy ports + mgmt port to
    // the host.
    let _toxi = Toxiproxy::default()
        .with_log_consumer(PrintlnConsumer)
        .with_network(&netns)
        .with_container_name(format!("toxi-{}", unique_id()))
        .start()
        .await
        .expect("could not start Toxiproxy container");
    println!("toxiproxy started");

    // Configure a Toxiproxy proxy for every redis port (client + bus). After
    // this, redis ↔ redis bus traffic and host ↔ redis client traffic both
    // traverse Toxiproxy, ready for fault injection in follow-up tests.
    let mgmt_base = format!("http://127.0.0.1:{TOXIPROXY_MANAGEMENT_PORT}");
    let http = reqwest::Client::new();
    for (i, (&[redis_client, redis_bus], &[proxy_client, proxy_bus])) in
        pairs.iter().zip(proxy_pairs.iter()).enumerate()
    {
        for (suffix, listen, upstream) in [
            ("client", proxy_client, redis_client),
            ("bus", proxy_bus, redis_bus),
        ] {
            http.post(format!("{mgmt_base}/proxies"))
                .json(&serde_json::json!({
                    "name":     format!("node{i}-{suffix}"),
                    // Bind 0.0.0.0 so traffic from Docker's published-port
                    // forward (which arrives on the netns's external
                    // interface, not loopback) is accepted in addition to
                    // intra-netns 127.0.0.1 traffic from peer redis nodes.
                    "listen":   format!("0.0.0.0:{listen}"),
                    "upstream": format!("127.0.0.1:{upstream}"),
                    "enabled":  true,
                }))
                .send()
                .await
                .expect("create proxy: request failed")
                .error_for_status()
                .expect("create proxy: bad status");
        }
    }
    println!("toxiproxy proxies registered");


    let mut cluster_addresses = vec![];

    'outer: for (&[redis_port, _], proxy_ports) in pairs.iter().zip(proxy_pairs.iter()) {
        let mut error = None;

        for attempt in 0..3 {
            match configure_cluster_node_announce(redis_port, proxy_ports).await {
                Ok(url) => {
                    cluster_addresses.push(url);
                    continue 'outer;
                }
                Err(err) => error = Some(err),
            }

            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        panic!("{}", error.unwrap());
    }

    // Form the cluster from inside the anchor. Because every node shares the
    // anchor's loopback, `127.0.0.1:<peer_port>` is valid as the bootstrap
    // address and as the address each node will gossip about itself.
    let mut cluster_cmd = vec![
        "redis-cli".to_string(),
        "--cluster".to_string(),
        "create".to_string(),
        "--cluster-replicas".to_string(),
        "1".to_string(),
        "--cluster-yes".to_string(),
    ];
    cluster_cmd.extend(cluster_addresses);
    let mut create_result = anchor
        .exec(ExecCommand::new(cluster_cmd))
        .await
        .expect("cluster create exec should succeed");
    let mut stdout = create_result.stdout().lines();
    while let Some(line) = stdout.next_line().await.unwrap() {
        println!("{line}");
    }
    println!("cluster created");

    // Connect from the host via the published ports and round-trip a value.
    let urls: Vec<String> = proxy_pairs
        .iter()
        .map(|&[client, _]| format!("redis://127.0.0.1:{client}"))
        .collect();

    // cluster-create returns when the bootstrap node sees "all agree", but
    // gossip across the proxies can still be lagging. Wait until every node
    // individually reports cluster_state:ok before issuing client traffic —
    // otherwise a MOVED redirect can land on a node that briefly thinks the
    // cluster is down.
    tokio::time::timeout(
        Duration::from_secs(5),
        wait_for_whole_cluster_state_ok(urls.clone()),
    )
    .await
    .expect("cluster did not stabilise within timeout");

    let config: RedisConfig = parse_yaml(
        &serde_json::to_string_pretty(&serde_json::json!({
            "cluster": { "urls": urls },
            // "response_timeout": "2s",
        }))
        .unwrap(),
        &ParseYamlOptions::default(),
    )
    .expect("config should parse");
    let client = RedisClient::new(config).expect("valid config");

    let mut conn = client.get().await.expect("should connect to cluster");
    conn.set("key", "hello").await.expect("SET should succeed");
    let val: Option<String> = conn.get("key").await.expect("GET should succeed");
    assert_eq!(val.as_deref(), Some("hello"));
}
