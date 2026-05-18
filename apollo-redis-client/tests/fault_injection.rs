use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis::AsyncTypedCommands as _;
use apollo_testcontainers_toxiproxy::{TOXIPROXY_MANAGEMENT_PORT, TOXIPROXY_PROXY_PORT, Toxiproxy};
use bb8::RunError;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use testcontainers::core::logs::LogFrame;
use testcontainers::core::logs::consumer::LogConsumer;
use testcontainers::{ContainerAsync, ImageExt as _};
use testcontainers_modules::redis::{REDIS_PORT, Redis};
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;

const REDIS_SETUP_ERR: &str = r#"Could not start Redis container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to configure your $DOCKER_HOST environment variable:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_id() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

struct ToxiproxyRedis {
    _redis: ContainerAsync<Redis>,
    _toxi: ContainerAsync<Toxiproxy>,
    proxy_port: u16,
    mgmt_base: String,
    proxy_name: String,
    http: reqwest::Client,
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

impl ToxiproxyRedis {
    async fn new() -> Self {
        let id = unique_id();
        let network = format!("toxi-redis-{id}");
        let redis_name = format!("redis-{id}");
        let toxiproxy_name = format!("toxi-{id}");
        let proxy_name = "redis".to_string();

        let _redis = Redis::default()
            .with_network(&network)
            .with_container_name(&redis_name)
            .start()
            .await
            .expect(REDIS_SETUP_ERR);

        let _toxi = Toxiproxy::default()
            .with_log_consumer(PrintlnConsumer)
            .with_network(&network)
            .with_container_name(&toxiproxy_name)
            .start()
            .await
            .expect("could not start Toxiproxy container");

        let mgmt_host = _toxi.get_host().await.unwrap();
        let mgmt_port = _toxi
            .get_host_port_ipv4(TOXIPROXY_MANAGEMENT_PORT)
            .await
            .unwrap();
        let proxy_port = _toxi
            .get_host_port_ipv4(TOXIPROXY_PROXY_PORT)
            .await
            .unwrap();
        let mgmt_base = format!("http://{mgmt_host}:{mgmt_port}");
        let http = reqwest::Client::new();

        // Register a proxy: Toxiproxy :TOXI_PROXY → redis-{id}:REDIS_PORT
        http.post(format!("{mgmt_base}/proxies"))
            .json(&serde_json::json!({
                "name":     &proxy_name,
                "listen":   format!("0.0.0.0:{TOXIPROXY_PROXY_PORT}"),
                "upstream": format!("{redis_name}:{REDIS_PORT}"),
                "enabled":  true,
            }))
            .send()
            .await
            .expect("failed to create Toxiproxy proxy");

        Self {
            _redis,
            _toxi,
            proxy_port,
            mgmt_base,
            proxy_name,
            http,
        }
    }

    /// Silently drop all bytes in both directions — equivalent to iptables DROP.
    async fn blackhole(&self) -> Toxic {
        self.add_toxic("blackhole", "timeout", serde_json::json!({ "timeout": 0 }))
            .await
    }

    /// Close existing TCP connections immediately — equivalent to iptables REJECT.
    async fn reset_peer(&self) -> Toxic {
        self.add_toxic("reset", "reset_peer", serde_json::json!({ "timeout": 0 }))
            .await
    }

    async fn disable(&self) {
        self.http
            .patch(format!("{}/proxies/{}", self.mgmt_base, self.proxy_name))
            .json(&serde_json::json!({ "enabled": false }))
            .send()
            .await
            .expect("failed to disable proxy");
    }

    async fn enable(&self) {
        self.http
            .patch(format!("{}/proxies/{}", self.mgmt_base, self.proxy_name))
            .json(&serde_json::json!({ "enabled": true }))
            .send()
            .await
            .expect("failed to enable proxy");
    }

    async fn add_toxic(&self, name: &str, kind: &str, attrs: serde_json::Value) -> Toxic {
        self.http
            .post(format!(
                "{}/proxies/{}/toxics",
                self.mgmt_base, self.proxy_name
            ))
            .json(&serde_json::json!({
                "name":       name,
                "type":       kind,
                "stream":     "downstream",
                "attributes": attrs,
            }))
            .send()
            .await
            .expect("failed to add toxic");
        Toxic {
            url: format!(
                "{}/proxies/{}/toxics/{name}",
                self.mgmt_base, self.proxy_name
            ),
            http: self.http.clone(),
        }
    }
}

/// A network fault injected via Toxiproxy. Call [`remove`](Toxic::remove) to lift it.
struct Toxic {
    url: String,
    http: reqwest::Client,
}

impl Toxic {
    async fn remove(self) {
        self.http
            .delete(&self.url)
            .send()
            .await
            .expect("failed to remove toxic");
    }
}

fn redis_client_at(port: u16) -> RedisClient {
    let variables = HashMap::from([("PORT".to_string(), port.to_string())]);
    let config: RedisConfig = apollo_configuration::parse_yaml(
        "url: redis://127.0.0.1:${env.PORT}",
        &ParseYamlOptions::default().variables(MapVariables(variables)),
    )
    .expect("config should parse");
    RedisClient::new(config).expect("valid config")
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_blackhole_fault() {
    let toxi = ToxiproxyRedis::new().await;
    let client = redis_client_at(toxi.proxy_port);

    client.get().await.unwrap().client_id().await.unwrap();

    // Inject a blackhole, dropping all traffic
    let fault = toxi.blackhole().await;

    // We expect a timeout here because the client will test the connection by default,
    // and this will time out
    let err = client
        .get()
        .await
        .map(drop)
        .expect_err("expected timeout during blackhole");
    match err {
        RunError::TimedOut => {}
        RunError::User(err) => panic!("expected timeout error, got: {err}"),
    }

    // Lift the fault: the pool should open a fresh connection and succeed.
    fault.remove().await;
    client.get().await.unwrap().client_id().await.unwrap();
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_reset_peer_fault() {
    let toxi = ToxiproxyRedis::new().await;
    let client = redis_client_at(toxi.proxy_port);

    client.get().await.unwrap().client_id().await.unwrap();

    // Inject a reset, closing all connections
    let fault = toxi.reset_peer().await;

    // We expect a timeout here because the client will test the connection by default,
    // and this will time out
    let err = client
        .get()
        .await
        .map(drop)
        .expect_err("expected timeout during blackhole");
    match err {
        RunError::TimedOut => {}
        RunError::User(err) => panic!("expected timeout error, got: {err}"),
    }

    // Lift the fault: the pool creates a new connection and succeeds.
    fault.remove().await;
    client.get().await.unwrap().client_id().await.unwrap();
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn test_startup_with_redis_unavailable() {
    let toxi = ToxiproxyRedis::new().await;

    // Disable the proxy before creating the client — simulates Redis being
    // unreachable at router startup.
    toxi.disable().await;
    let client = redis_client_at(toxi.proxy_port);

    assert!(
        client.get().await.is_err(),
        "expected connection failure while proxy is disabled"
    );

    // Re-enable the proxy: the client should connect and serve requests.
    toxi.enable().await;
    client.get().await.unwrap().client_id().await.unwrap();
}
