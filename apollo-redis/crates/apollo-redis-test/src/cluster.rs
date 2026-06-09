//! Redis Cluster + per-node Toxiproxy fixture.

use std::collections::HashMap;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use std::time::Duration;

use apollo_errors::Error;
use apollo_errors::miette;
use apollo_http_client::HttpBody;
use apollo_http_client::HttpClient;
use apollo_http_client::HttpClientConfig;
use apollo_http_client::HttpClientError;
use http_body_util::BodyExt as _;
use http_body_util::Empty;
use testcontainers::GenericImage;
use testcontainers::ImageExt;
use testcontainers::TestcontainersError;
use testcontainers::core::ContainerAsync;
use testcontainers::core::ContainerPort;
use testcontainers::core::ExecCommand;
use testcontainers::core::WaitFor;
use testcontainers::runners::AsyncRunner;
use tokio::io::AsyncReadExt as _;
use tower::ServiceExt;

use crate::node::NodeHandle;
use crate::node::NodeInfo;
use crate::ports;
use crate::topology::ClusterTopology;
use crate::topology::parse_cluster_nodes;
use crate::toxiproxy::ToxiproxyClient;
use crate::toxiproxy::ToxiproxyError;

const REDIS_IMAGE: &str = "redis";
const REDIS_TAG: &str = "7-alpine";
const TOXIPROXY_IMAGE: &str = "ghcr.io/shopify/toxiproxy";
const TOXIPROXY_TAG: &str = "2.12.0";
const READY_TIMEOUT: Duration = Duration::from_secs(30);
const READY_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Errors produced when building or driving a [`TestCluster`].
#[non_exhaustive]
#[derive(Debug, Error, miette::Diagnostic)]
pub enum ClusterError {
    /// The builder was given a configuration that can't produce a cluster.
    #[error("invalid cluster configuration: {message}")]
    #[diagnostic(code(apollo_redis_test::cluster::invalid_config))]
    InvalidConfig {
        /// Why the configuration was rejected.
        message: String,
    },

    /// Host ports could not be allocated for the fixture.
    #[error("failed to allocate host ports")]
    #[diagnostic(code(apollo_redis_test::cluster::port_allocation))]
    PortAllocation {
        /// The I/O error from `TcpListener::bind`.
        #[from]
        source: std::io::Error,
    },

    /// A `testcontainers` operation failed.
    #[error("docker container error")]
    #[diagnostic(code(apollo_redis_test::cluster::container))]
    Container {
        /// The underlying testcontainers error.
        #[from]
        source: TestcontainersError,
    },

    /// The HTTP client used to talk to Toxiproxy could not be built.
    #[error("failed to build HTTP client for Toxiproxy")]
    #[diagnostic(code(apollo_redis_test::cluster::http_client))]
    HttpClient {
        /// The apollo-http-client build error.
        #[from]
        source: HttpClientError,
    },

    /// A Toxiproxy management API call failed while setting up the fixture.
    #[error("toxiproxy setup failed")]
    #[diagnostic(code(apollo_redis_test::cluster::toxiproxy))]
    Toxiproxy {
        /// The underlying Toxiproxy error.
        #[from]
        source: ToxiproxyError,
    },

    /// `redis-cli --cluster create` failed.
    #[error("cluster bootstrap failed: {detail}")]
    #[diagnostic(code(apollo_redis_test::cluster::bootstrap))]
    Bootstrap {
        /// Detail extracted from `redis-cli` exit code, stdout, and stderr.
        detail: String,
    },

    /// A Redis command issued by the fixture failed.
    #[error("redis command failed")]
    #[diagnostic(code(apollo_redis_test::cluster::redis))]
    Redis {
        /// The underlying redis error.
        #[from]
        source: redis::RedisError,
    },

    /// `CLUSTER NODES` output could not be parsed.
    #[error("could not parse CLUSTER NODES output: {message}")]
    #[diagnostic(code(apollo_redis_test::cluster::parse_topology))]
    ParseTopology {
        /// Why the output didn't parse.
        message: String,
    },

    /// The cluster did not reach `cluster_state:ok` on every node within the bounded window.
    #[error("cluster did not become ready within {timeout:?}: {detail}")]
    #[diagnostic(code(apollo_redis_test::cluster::not_ready))]
    NotReady {
        /// The bounded wait window.
        timeout: Duration,
        /// Last observation that prevented readiness.
        detail: String,
    },
}

type Result<T> = std::result::Result<T, ClusterError>;

/// Builder for a [`TestCluster`].
pub struct TestClusterBuilder {
    primaries: usize,
    replicas_per_primary: usize,
    cluster_node_timeout: Duration,
}

impl TestClusterBuilder {
    fn new() -> Self {
        Self {
            primaries: 3,
            replicas_per_primary: 1,
            cluster_node_timeout: Duration::from_secs(2),
        }
    }

    /// Set the number of primary nodes.
    pub fn primaries(mut self, n: usize) -> Self {
        self.primaries = n;
        self
    }

    /// Set the number of replicas per primary.
    pub fn replicas_per_primary(mut self, n: usize) -> Self {
        self.replicas_per_primary = n;
        self
    }

    /// Set the cluster's `cluster-node-timeout`.
    ///
    /// Used by every Redis node's failure detector. Lower values speed up failover at the cost
    /// of less tolerance for transient gossip delays.
    pub fn cluster_node_timeout(mut self, d: Duration) -> Self {
        self.cluster_node_timeout = d;
        self
    }

    /// Bring up the cluster and return the handle.
    pub async fn start(self) -> Result<TestCluster> {
        if self.primaries == 0 {
            return Err(ClusterError::InvalidConfig {
                message: "primaries must be >= 1".into(),
            });
        }

        TestCluster::start_inner(TestClusterConfig {
            primaries: self.primaries,
            replicas_per_primary: self.replicas_per_primary,
            cluster_node_timeout: self.cluster_node_timeout,
        })
        .await
    }
}

struct TestClusterConfig {
    primaries: usize,
    replicas_per_primary: usize,
    cluster_node_timeout: Duration,
}

/// A Redis Cluster for testing, running in Docker.
///
/// Network failures can be injected between the cluster and clients, or between individual nodes.
///
/// Start a cluster using [`TestCluster::builder`].
pub struct TestCluster {
    config: TestClusterConfig,
    nodes: Vec<NodeInfo>,
    toxiproxy: ToxiproxyClient,
    _anchor: ContainerAsync<GenericImage>,
    _other_redis_nodes: Vec<ContainerAsync<GenericImage>>,
    _toxiproxy_container: ContainerAsync<GenericImage>,
    _ports: ports::AllocatedPorts,
}

impl TestCluster {
    /// Create a test cluster.
    pub fn builder() -> TestClusterBuilder {
        TestClusterBuilder::new()
    }

    /// Iterate over every node in the cluster.
    pub fn nodes(&self) -> impl ExactSizeIterator<Item = NodeHandle<'_>> + '_ {
        self.nodes
            .iter()
            .map(move |info| NodeHandle::new(info, &self.toxiproxy))
    }

    /// Return the proxy URLs for every node.
    pub fn urls(&self) -> impl ExactSizeIterator<Item = url::Url> + '_ {
        self.nodes.iter().map(|info| info.url.clone())
    }

    /// Wait until every node reports `cluster_state:ok`. Bounded to 30 s.
    pub async fn wait_until_ready(&self) -> Result<()> {
        wait_for_cluster_ok(&self.nodes).await
    }

    /// Return the current cluster topology as observed by the first reachable node.
    pub async fn topology(&self) -> Result<ClusterTopology<'_>> {
        let nodes_output = read_cluster_nodes(&self.nodes).await?;
        let port_to_index = build_port_index(&self.nodes);
        let primaries = parse_cluster_nodes(&nodes_output, &port_to_index)?;
        Ok(ClusterTopology {
            fixture: self,
            primaries,
        })
    }

    pub(crate) fn node_handle(&self, index: usize) -> NodeHandle<'_> {
        NodeHandle::new(&self.nodes[index], &self.toxiproxy)
    }

    async fn start_inner(config: TestClusterConfig) -> Result<Self> {
        let node_count = config.primaries * (1 + config.replicas_per_primary);

        // Layout: [client...] [bus...] [proxy_client...] [proxy_bus...] [toxiproxy_admin].
        let ports = ports::AllocatedPorts::new(node_count * 4 + 1)?;
        let toxiproxy_admin_port = ports[node_count * 4];

        let nodes = (0..node_count)
            .map(|i| {
                let proxy_client_port = ports[node_count * 2 + i];
                let url = url::Url::parse(&format!("redis://127.0.0.1:{proxy_client_port}"))
                    .expect("constructed from valid port");
                NodeInfo {
                    redis_client_port: ports[i],
                    redis_bus_port: ports[node_count + i],
                    proxy_client_port,
                    proxy_bus_port: ports[node_count * 3 + i],
                    client_proxy_name: format!("node{i}-client"),
                    bus_proxy_name: format!("node{i}-bus"),
                    url,
                }
            })
            .collect::<Vec<_>>();

        let anchor_name = unique_container_name();
        let cluster_node_timeout_ms = config.cluster_node_timeout.as_millis().max(1) as u64;

        // Spin up the redis nodes.

        println!("start_anchor");
        let anchor = start_anchor(
            &anchor_name,
            &nodes,
            toxiproxy_admin_port,
            cluster_node_timeout_ms,
        )
        .await?;

        let mut other_redis_nodes = Vec::with_capacity(node_count - 1);
        for node in &nodes[1..] {
            println!("start_redis_node");
            other_redis_nodes
                .push(start_redis_node(&anchor_name, node, cluster_node_timeout_ms).await?);
        }

        // Spin up the proxies.

        println!("start_toxiproxy");
        let toxiproxy_container = start_toxiproxy(&anchor_name, toxiproxy_admin_port).await?;

        let http = HttpClient::new(&HttpClientConfig::default())?;
        let toxiproxy_base = url::Url::parse(&format!("http://127.0.0.1:{toxiproxy_admin_port}"))
            .expect("constructed from valid port");

        // It might take Docker a while to link up all the ports, even if the containers log that
        // they're ready. Try to talk to Toxiproxy before we do anything.
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let request = http::Request::get(toxiproxy_base.to_string())
                    .body(HttpBody::new(
                        Empty::new().map_err(|infallible| match infallible {}),
                    ))
                    .unwrap();
                let result = http.clone().oneshot(request).await;

                if result.is_ok() {
                    // Toxiproxy is reachable
                    break;
                }
            }
        })
        .await
        .unwrap();

        let toxiproxy = ToxiproxyClient::new(http, toxiproxy_base);

        for node in &nodes {
            toxiproxy
                .create_proxy(
                    &node.client_proxy_name,
                    &format!("0.0.0.0:{}", node.proxy_client_port),
                    &format!("127.0.0.1:{}", node.redis_client_port),
                )
                .await?;
            toxiproxy
                .create_proxy(
                    &node.bus_proxy_name,
                    &format!("0.0.0.0:{}", node.proxy_bus_port),
                    &format!("127.0.0.1:{}", node.redis_bus_port),
                )
                .await?;
        }

        println!("bootstrap_cluster");
        bootstrap_cluster(&anchor, &nodes, config.replicas_per_primary).await?;
        println!("wait_for_cluster_ok");
        wait_for_cluster_ok(&nodes).await?;
        println!("wait_for_stable_topology");
        // wait_for_stable_topology(&nodes, config.primaries, config.replicas_per_primary).await?;

        Ok(TestCluster {
            config,
            nodes,
            toxiproxy,
            _anchor: anchor,
            _other_redis_nodes: other_redis_nodes,
            _toxiproxy_container: toxiproxy_container,
            _ports: ports,
        })
    }
}

fn unique_container_name() -> String {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    format!("apollo-redis-test-{pid}-{n}")
}

async fn start_anchor(
    anchor_name: &str,
    nodes: &[NodeInfo],
    toxiproxy_admin_port: u16,
    cluster_node_timeout_ms: u64,
) -> Result<ContainerAsync<GenericImage>> {
    let mut image = GenericImage::new(REDIS_IMAGE, REDIS_TAG)
        .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
        .with_container_name(anchor_name);
    for node in nodes {
        image = image
            .with_mapped_port(
                node.redis_client_port,
                ContainerPort::Tcp(node.redis_client_port),
            )
            .with_mapped_port(node.redis_bus_port, ContainerPort::Tcp(node.redis_bus_port))
            .with_mapped_port(
                node.proxy_client_port,
                ContainerPort::Tcp(node.proxy_client_port),
            )
            .with_mapped_port(node.proxy_bus_port, ContainerPort::Tcp(node.proxy_bus_port));
    }
    let image = image
        .with_mapped_port(
            toxiproxy_admin_port,
            ContainerPort::Tcp(toxiproxy_admin_port),
        )
        .with_cmd(redis_server_cmd(&nodes[0], cluster_node_timeout_ms));
    Ok(image.start().await?)
}

async fn start_redis_node(
    anchor_name: &str,
    node: &NodeInfo,
    cluster_node_timeout_ms: u64,
) -> Result<ContainerAsync<GenericImage>> {
    let image = GenericImage::new(REDIS_IMAGE, REDIS_TAG)
        .with_wait_for(WaitFor::message_on_stdout("Ready to accept connections"))
        .with_network(format!("container:{anchor_name}"))
        .with_cmd(redis_server_cmd(node, cluster_node_timeout_ms));
    Ok(image.start().await?)
}

struct PrintlnConsumer;
impl testcontainers::core::logs::consumer::LogConsumer for PrintlnConsumer {
    fn accept<'a>(
        &'a self,
        record: &'a testcontainers::core::logs::LogFrame,
    ) -> futures::future::BoxFuture<'a, ()> {
        Box::pin(async move {
            match record {
                testcontainers::core::logs::LogFrame::StdOut(bytes) => {
                    print!("{}", String::from_utf8_lossy(bytes));
                }
                testcontainers::core::logs::LogFrame::StdErr(bytes) => {
                    eprint!("{}", String::from_utf8_lossy(bytes));
                }
            }
        })
    }
}

async fn start_toxiproxy(
    anchor_name: &str,
    admin_port: u16,
) -> Result<ContainerAsync<GenericImage>> {
    let image = GenericImage::new(TOXIPROXY_IMAGE, TOXIPROXY_TAG)
        .with_wait_for(WaitFor::message_on_stdout("Starting Toxiproxy HTTP server"))
        .with_log_consumer(PrintlnConsumer)
        .with_network(format!("container:{anchor_name}"))
        .with_cmd(vec![
            "-host".to_string(),
            "0.0.0.0".to_string(),
            "-port".to_string(),
            admin_port.to_string(),
        ]);
    Ok(image.start().await?)
}

fn redis_server_cmd(node: &NodeInfo, cluster_node_timeout_ms: u64) -> Vec<String> {
    vec![
        "redis-server".to_string(),
        "--port".into(),
        node.redis_client_port.to_string(),
        "--cluster-enabled".into(),
        "yes".into(),
        "--cluster-config-file".into(),
        format!("nodes-{}.conf", node.redis_client_port),
        "--cluster-port".into(),
        node.redis_bus_port.to_string(),
        "--cluster-node-timeout".into(),
        cluster_node_timeout_ms.to_string(),
        "--cluster-announce-ip".into(),
        "127.0.0.1".into(),
        "--cluster-announce-port".into(),
        node.proxy_client_port.to_string(),
        "--cluster-announce-bus-port".into(),
        node.proxy_bus_port.to_string(),
        "--bind".into(),
        "0.0.0.0".into(),
        "--appendonly".into(),
        "no".into(),
        "--save".into(),
        String::new(),
    ]
}

async fn bootstrap_cluster(
    anchor: &ContainerAsync<GenericImage>,
    nodes: &[NodeInfo],
    replicas_per_primary: usize,
) -> Result<()> {
    let mut argv: Vec<String> = vec![
        "redis-cli".into(),
        "--cluster".into(),
        "create".into(),
        "--cluster-replicas".into(),
        replicas_per_primary.to_string(),
        "--cluster-yes".into(),
    ];
    for node in nodes {
        argv.push(format!("127.0.0.1:{}", node.proxy_client_port));
    }

    let mut exec = anchor.exec(ExecCommand::new(argv)).await?;
    let mut stdout = String::new();
    exec.stdout()
        .read_to_string(&mut stdout)
        .await
        .map_err(|e| ClusterError::Bootstrap {
            detail: format!("reading redis-cli stdout: {e}"),
        })?;
    let mut stderr = String::new();
    exec.stderr()
        .read_to_string(&mut stderr)
        .await
        .map_err(|e| ClusterError::Bootstrap {
            detail: format!("reading redis-cli stderr: {e}"),
        })?;
    let exit_code = exec.exit_code().await?;

    if exit_code != Some(0) {
        return Err(ClusterError::Bootstrap {
            detail: format!(
                "redis-cli --cluster create exited with {exit_code:?}: stdout={stdout:?} stderr={stderr:?}",
            ),
        });
    }
    Ok(())
}

/// Wait for all cluster nodes to report `cluster_state:ok`.
async fn wait_for_cluster_ok(nodes: &[NodeInfo]) -> Result<()> {
    let start = std::time::Instant::now();
    let mut last_detail = String::from("no observation");
    loop {
        let mut all_ok = true;
        for node in nodes {
            match cluster_info(node).await {
                Ok(info) if info.contains("cluster_state:ok") => {}
                Ok(info) => {
                    all_ok = false;
                    last_detail = format!("node {}: not yet ok ({})", node.url, info.trim());
                    break;
                }
                Err(e) => {
                    all_ok = false;
                    last_detail = format!("node {}: {e}", node.url);
                    break;
                }
            }
        }
        if all_ok {
            return Ok(());
        }
        if start.elapsed() >= READY_TIMEOUT {
            return Err(ClusterError::NotReady {
                timeout: READY_TIMEOUT,
                detail: last_detail,
            });
        }
        tokio::time::sleep(READY_POLL_INTERVAL).await;
    }
}

async fn cluster_info(node: &NodeInfo) -> Result<String> {
    let client = redis::Client::open(node.url.as_str())?;
    let mut conn = client.get_multiplexed_async_connection().await?;
    let info: String = redis::cmd("CLUSTER")
        .arg("INFO")
        .query_async(&mut conn)
        .await?;
    Ok(info)
}

/// Wait for all cluster nodes to report the same, expected topology.
async fn wait_for_stable_topology(
    nodes: &[NodeInfo],
    expected_primaries: usize,
    expected_replicas_per_primary: usize,
) -> Result<()> {
    let port_to_index = build_port_index(nodes);
    let mut last_detail = "no observation".to_string();

    tokio::time::timeout(READY_TIMEOUT, async {
        loop {
            match read_cluster_nodes(nodes).await {
                Ok(output) => match parse_cluster_nodes(&output, &port_to_index) {
                    Ok(primaries) => {
                        let Some(detail) = topology_completeness(
                            &primaries,
                            expected_primaries,
                            expected_replicas_per_primary,
                        ) else {
                            return;
                        };
                        last_detail = detail;
                    }
                    Err(e) => last_detail = format!("parse error: {e}"),
                },
                Err(e) => last_detail = format!("no node reachable for CLUSTER NODES: {e}"),
            }
            tokio::time::sleep(READY_POLL_INTERVAL).await;
        }
    })
    .await
    .map_err(|_err| ClusterError::NotReady {
        timeout: READY_TIMEOUT,
        detail: last_detail,
    })
}

/// Returns `None` when the topology is complete, or `Some(detail)` describing why it isn't.
fn topology_completeness(
    primaries: &[crate::topology::PrimaryRecord],
    expected_primaries: usize,
    expected_replicas_per_primary: usize,
) -> Option<String> {
    if primaries.len() != expected_primaries {
        return Some(format!(
            "expected {expected_primaries} primaries, observed {}",
            primaries.len(),
        ));
    }
    for primary in primaries {
        if primary.replica_indices.len() != expected_replicas_per_primary {
            return Some(format!(
                "primary {} has {} replicas, expected {expected_replicas_per_primary}",
                primary.node_index,
                primary.replica_indices.len(),
            ));
        }
    }
    // Slot coverage must be exhaustive (every slot owned by exactly one primary).
    let mut coverage = [0u8; 16384];
    for primary in primaries {
        for range in &primary.slots {
            for slot in range.start..=range.end {
                coverage[slot as usize] += 1;
            }
        }
    }
    if let Some(slot) = coverage.iter().position(|&c| c != 1) {
        return Some(format!(
            "slot {slot} is owned by {} primaries (expected exactly 1)",
            coverage[slot],
        ));
    }
    None
}

/// Read the `cluster nodes` response from the first node that replies successfully.
async fn read_cluster_nodes(nodes: &[NodeInfo]) -> Result<String> {
    let mut last_err = None;
    for node in nodes {
        match cluster_nodes(node).await {
            Ok(output) => return Ok(output),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| ClusterError::InvalidConfig {
        message: "no nodes configured".into(),
    }))
}

async fn cluster_nodes(node: &NodeInfo) -> Result<String> {
    let client = redis::Client::open(node.url.as_str())?;
    let mut conn = client.get_multiplexed_async_connection().await?;
    let output: String = redis::cmd("CLUSTER")
        .arg("NODES")
        .query_async(&mut conn)
        .await?;
    Ok(output)
}

fn build_port_index(nodes: &[NodeInfo]) -> HashMap<u16, usize> {
    nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.proxy_client_port, i))
        .collect()
}
