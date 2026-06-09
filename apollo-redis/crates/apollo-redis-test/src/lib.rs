//! Redis Cluster + per-node Toxiproxy fixture for integration tests.
//!
//! Brings up a Redis Cluster of `N` primaries × `M` replicas per primary in Docker, with a
//! Toxiproxy in front of every node's client port and bus port. The returned [`TestCluster`]
//! handle owns the containers — dropping it tears down the cluster, Toxiproxy, and the Docker
//! network — and exposes node URLs (for `RedisConfig`), per-node fault control, and a
//! topology snapshot.
//!
//! # Example
//!
//! ```no_run
//! use std::time::Duration;
//!
//! use apollo_redis_test::TestCluster;
//! use apollo_redis_test::Toxic;
//! use apollo_redis_test::ToxicDirection;
//!
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let cluster = TestCluster::builder()
//!     .primaries(3)
//!     .replicas_per_primary(1)
//!     .cluster_node_timeout(Duration::from_secs(2))
//!     .start()
//!     .await?;
//!
//! // Cluster seed URLs for apollo-redis-client's RedisConfig:
//! let urls: Vec<url::Url> = cluster.urls().collect();
//!
//! // Inject a silent partition on the bus port of the primary owning slot 0:
//! let topology = cluster.topology().await?;
//! let owner = topology.primary_for_slot(0).expect("slot owned");
//! owner
//!     .handle()
//!     .add_bus_toxic(
//!         "blackhole",
//!         ToxicDirection::Downstream,
//!         Toxic::Timeout { timeout: Duration::ZERO },
//!     )
//!     .await?;
//! # Ok(()) }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod cluster;
mod node;
mod ports;
mod topology;
mod toxiproxy;

pub use cluster::ClusterError;
pub use cluster::TestCluster;
pub use cluster::TestClusterBuilder;
pub use node::NodeHandle;
pub use topology::ClusterTopology;
pub use topology::PrimaryView;
pub use topology::SlotRange;
pub use toxiproxy::Toxic;
pub use toxiproxy::ToxicDirection;
pub use toxiproxy::ToxiproxyError;
