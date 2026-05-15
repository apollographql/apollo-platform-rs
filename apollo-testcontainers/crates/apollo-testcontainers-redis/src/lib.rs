use std::borrow::Cow;

use testcontainers::core::{ContainerPort, ContainerState, ExecCommand, Mount, WaitFor};
use testcontainers::{CopyToContainer, Image, TestcontainersError};

pub use testcontainers_modules::redis::REDIS_PORT;

pub use testcontainers_modules::valkey::VALKEY_PORT;
pub use testcontainers_modules::valkey::Valkey;

#[derive(Default)]
pub struct Redis;

impl Image for Redis {
    fn name(&self) -> &str {
        "redis"
    }

    fn tag(&self) -> &str {
        "7.2-alpine"
    }

    fn ready_conditions(&self) -> Vec<WaitFor> {
        vec![WaitFor::message_on_stdout("Ready to accept connections")]
    }
}

#[derive(Default)]
pub struct RedisClusterNode {
    // TODO(@goto-bus-stop): this should be a wrapper supporting Redis or Valkey
    inner: Redis,
    port_s: String,
}

impl Image for RedisClusterNode {
    fn name(&self) -> &str {
        self.inner.name()
    }

    fn tag(&self) -> &str {
        self.inner.tag()
    }

    fn ready_conditions(&self) -> Vec<WaitFor> {
        self.inner.ready_conditions()
    }

    fn env_vars(
        &self,
    ) -> impl IntoIterator<Item = (impl Into<Cow<'_, str>>, impl Into<Cow<'_, str>>)> {
        self.inner.env_vars()
    }

    fn mounts(&self) -> impl IntoIterator<Item = &Mount> {
        self.inner.mounts()
    }

    fn copy_to_sources(&self) -> impl IntoIterator<Item = &CopyToContainer> {
        self.inner.copy_to_sources()
    }

    fn entrypoint(&self) -> Option<&str> {
        self.inner.entrypoint()
    }

    fn cmd(&self) -> impl IntoIterator<Item = impl Into<Cow<'_, str>>> {
        vec![
            "redis-server",
            "--cluster-enabled",
            "yes",
            "--port",
            self.port_s.as_str(),
        ]
    }

    fn expose_ports(&self) -> &[ContainerPort] {
        self.inner.expose_ports()
    }

    fn exec_after_start(
        &self,
        cs: ContainerState,
    ) -> Result<Vec<ExecCommand>, TestcontainersError> {
        self.inner.exec_after_start(cs)
    }

    fn exec_before_ready(
        &self,
        cs: ContainerState,
    ) -> Result<Vec<ExecCommand>, TestcontainersError> {
        self.inner.exec_before_ready(cs)
    }
}
