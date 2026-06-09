//! Per-node fault control: enable/disable a node's client or bus proxy, and install/remove
//! named toxics on either.

use crate::toxiproxy::Toxic;
use crate::toxiproxy::ToxicDirection;
use crate::toxiproxy::ToxiproxyClient;
use crate::toxiproxy::ToxiproxyError;

/// Per-node metadata. One per fixture node; owned by [`crate::TestCluster`].
pub(crate) struct NodeInfo {
    pub(crate) redis_client_port: u16,
    pub(crate) redis_bus_port: u16,
    pub(crate) proxy_client_port: u16,
    pub(crate) proxy_bus_port: u16,
    pub(crate) client_proxy_name: String,
    pub(crate) bus_proxy_name: String,
    /// `redis://127.0.0.1:<proxy_client_port>` — the URL the test client uses.
    pub(crate) url: url::Url,
}

/// Per-node fault-control handle borrowed from a [`crate::TestCluster`].
///
/// Operations target one of the two Toxiproxy proxies fronting the node: its client port
/// (Redis command traffic) and its bus port (cluster gossip / failure detection). Most
/// failover-shaped tests want to disrupt the bus port; client-port-only disruption only
/// breaks client traffic, not the cluster's view of node health.
pub struct NodeHandle<'a> {
    info: &'a NodeInfo,
    toxiproxy: &'a ToxiproxyClient,
}

impl<'a> NodeHandle<'a> {
    pub(crate) fn new(info: &'a NodeInfo, toxiproxy: &'a ToxiproxyClient) -> Self {
        Self { info, toxiproxy }
    }

    /// The URL the test client uses to reach this node (through its Toxiproxy client proxy).
    pub fn url(&self) -> &'a url::Url {
        &self.info.url
    }

    /// Enables the client proxy: connections are accepted again and traffic flows.
    pub async fn enable_clients(&self) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .set_proxy_enabled(&self.info.client_proxy_name, true)
            .await
    }

    /// Enables the bus proxy: cluster gossip flows again.
    pub async fn enable_bus(&self) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .set_proxy_enabled(&self.info.bus_proxy_name, true)
            .await
    }

    /// Enables both proxies.
    pub async fn enable_all(&self) -> Result<(), ToxiproxyError> {
        self.enable_clients().await?;
        self.enable_bus().await
    }

    /// Disables the client proxy: existing connections are dropped (RST) and new ones rejected.
    pub async fn disable_clients(&self) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .set_proxy_enabled(&self.info.client_proxy_name, false)
            .await
    }

    /// Disables the bus proxy: cluster gossip is dropped.
    pub async fn disable_bus(&self) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .set_proxy_enabled(&self.info.bus_proxy_name, false)
            .await
    }

    /// Disables both proxies.
    pub async fn disable_all(&self) -> Result<(), ToxiproxyError> {
        self.disable_clients().await?;
        self.disable_bus().await
    }

    /// Installs a named toxic on the client proxy.
    pub async fn add_client_toxic(
        &self,
        name: &str,
        direction: ToxicDirection,
        toxic: Toxic,
    ) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .add_toxic(&self.info.client_proxy_name, name, direction, &toxic)
            .await
    }

    /// Installs a named toxic on the bus proxy.
    pub async fn add_bus_toxic(
        &self,
        name: &str,
        direction: ToxicDirection,
        toxic: Toxic,
    ) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .add_toxic(&self.info.bus_proxy_name, name, direction, &toxic)
            .await
    }

    /// Removes a previously-installed toxic from the client proxy.
    pub async fn remove_client_toxic(&self, name: &str) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .remove_toxic(&self.info.client_proxy_name, name)
            .await
    }

    /// Removes a previously-installed toxic from the bus proxy.
    pub async fn remove_bus_toxic(&self, name: &str) -> Result<(), ToxiproxyError> {
        self.toxiproxy
            .remove_toxic(&self.info.bus_proxy_name, name)
            .await
    }
}
