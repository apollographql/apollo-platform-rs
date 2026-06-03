//! Smoke test: bring the cluster fixture up, round-trip via `apollo_redis_client::RedisClient`,
//! disable one node's proxy, observe the fault, re-enable, observe recovery.

use std::collections::HashMap;
use std::time::Duration;
use std::time::Instant;

use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::parse_yaml;
use apollo_redis_client::RedisClient;
use apollo_redis_client::config::RedisConfig;
use apollo_redis_client::redis;
use apollo_redis_client::redis::AsyncTypedCommands as _;
use apollo_redis_test::TestCluster;
use indoc::indoc;

const FAULT_OBSERVATION_TIMEOUT: Duration = Duration::from_secs(10);
const RECOVERY_TIMEOUT: Duration = Duration::from_secs(10);
const RECOVERY_POLL_INTERVAL: Duration = Duration::from_millis(200);

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn smoke_test_cluster_round_trip_with_fault_and_recovery() {
    // 1. Bring the cluster up. `start()` waits for both `cluster_state:ok` on every node and
    //    a converged topology (all primaries with slot ranges, all replicas attached).
    let cluster = TestCluster::builder()
        .start()
        .await
        .expect("cluster starts");

    // 2. Every primary slot range is owned, replicas point at the configured primaries.
    let topology = cluster.topology().await.expect("topology snapshot");
    assert_eq!(
        topology.primaries().count(),
        3,
        "expected 3 primaries with default config",
    );

    // 3. Round-trip a key via apollo-redis-client.
    // XXX(@goto-bus-stop): might want to expose this in a way that it can be passed straight to
    // `RedisClient::new`?
    let urls: Vec<_> = cluster.urls().collect();
    assert_eq!(urls.len(), 6, "3 primaries + 1 replica each = 6 nodes");

    let client = build_redis_client(&urls);
    let mut conn = client.get().await.expect("get connection");

    const KEY: &str = "apollo-redis-test:smoke";
    conn.set(KEY, "hello").await.expect("set");
    let value = conn.get(KEY).await.expect("get");
    assert_eq!(value, Some("hello".to_string()));

    // 4. Find the primary owning that key's slot, and the replicas of that primary.
    let slot: u16 = redis::cmd("CLUSTER")
        .arg("KEYSLOT")
        .arg(KEY)
        .query_async(&mut conn)
        .await
        .expect("CLUSTER KEYSLOT");
    let topology = cluster.topology().await.expect("topology");
    let owner = topology.primary_for_slot(slot).expect("slot is owned");

    dbg!(slot, owner.handle().url());

    // 5. Disable the client proxy on the primary and every replica that could serve
    //    reads for this slot.
    owner
        .handle()
        .disable_clients()
        .await
        .expect("disable primary client proxy");
    for replica in owner.replicas() {
        replica
            .disable_clients()
            .await
            .expect("disable replica client proxy");
    }

    // 6. Subsequent commands for this key must fail within bounded latency.
    let start = Instant::now();
    let observation = async {
        let mut conn = client.get().await.map_err(|e| e.to_string())?;

        // Check if the keyslot migrated in the mean time..?
        let slot: u16 = redis::cmd("CLUSTER")
            .arg("KEYSLOT")
            .arg(KEY)
            .query_async(&mut conn)
            .await
            .expect("CLUSTER KEYSLOT");
        let topology = cluster.topology().await.expect("topology");
        let owner = topology.primary_for_slot(slot).expect("slot is owned");

        dbg!(slot, owner.handle().url());

        conn.get(KEY).await.map_err(|e| e.to_string())
    }
    .await;
    let elapsed = start.elapsed();

    assert!(
        observation.is_err(),
        "expected error after disabling owning primary + replicas, got {observation:?}",
    );
    assert!(
        elapsed <= FAULT_OBSERVATION_TIMEOUT,
        "fault should be observable within {FAULT_OBSERVATION_TIMEOUT:?}; took {elapsed:?}",
    );

    // 7. Re-enable everything we disabled. Topology may have shifted under us if a
    //    failover happened, so re-fetch.
    let topology = cluster.topology().await.expect("topology");
    let owner = topology
        .primary_for_slot(slot)
        .expect("slot is still owned");
    owner
        .handle()
        .enable_clients()
        .await
        .expect("enable primary");
    for replica in owner.replicas() {
        replica.enable_clients().await.expect("enable replica");
    }

    // 8. Within a bounded window, a fresh connection should serve the key again.
    let recovery_start = Instant::now();
    loop {
        if let Ok(mut conn) = client.get().await
            && let Ok(Some(value)) = conn.get(KEY).await
        {
            assert_eq!(value, "hello", "recovered value mismatch");
            break;
        }
        if recovery_start.elapsed() >= RECOVERY_TIMEOUT {
            panic!("did not recover within {RECOVERY_TIMEOUT:?}");
        }
        tokio::time::sleep(RECOVERY_POLL_INTERVAL).await;
    }
}

/// Builds a [`RedisClient`] against the cluster's seed URLs.
///
/// Uses the standard `parse_yaml` + variable-substitution pattern so the substitution path
/// matches what end-users hit through `${env.…}` in their configs.
fn build_redis_client(urls: &[url::Url]) -> RedisClient {
    let vars: HashMap<String, String> = urls
        .iter()
        .enumerate()
        .map(|(i, u)| (format!("URL_{i}"), u.to_string()))
        .collect();
    let yaml = indoc! {r#"
        cluster:
          urls:
            - ${env.URL_0}
            - ${env.URL_1}
            - ${env.URL_2}
            - ${env.URL_3}
            - ${env.URL_4}
            - ${env.URL_5}
          read_routing_strategy: primary
    "#};
    let config: RedisConfig = parse_yaml(
        yaml,
        &ParseYamlOptions::default().variables(MapVariables(vars)),
    )
    .expect("config parses");
    RedisClient::new(config).expect("valid config")
}
