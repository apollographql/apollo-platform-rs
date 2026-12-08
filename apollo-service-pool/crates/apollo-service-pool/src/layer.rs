use tower::Layer;

use crate::Pooled;
use crate::ServicePoolConfig;
use crate::config::default_max_idle;

/// A layer that wraps a service in a [`Pooled`] handle.
///
/// Each service the layer wraps gets its own pool. `name` identifies the pool in its metrics;
/// pools that share a name are reported together.
#[derive(Clone, Debug)]
pub struct PooledLayer {
    name: &'static str,
    max_idle: usize,
}

impl PooledLayer {
    /// Creates a layer whose pools are named `name` and configured by `config`.
    ///
    /// If `config.max_idle` is unset, each pool keeps up to 8 idle instances for each CPU
    /// available to the process.
    pub fn new(name: &'static str, config: &ServicePoolConfig) -> Self {
        Self {
            name,
            max_idle: config.max_idle.unwrap_or_else(default_max_idle),
        }
    }
}

impl<S> Layer<S> for PooledLayer {
    type Service = Pooled<S>;

    fn layer(&self, service: S) -> Self::Service {
        Pooled::new(self.name, self.max_idle, service)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_max_idle_keeps_eight_per_cpu() {
        let cpus = std::thread::available_parallelism().unwrap().get();

        let layer = PooledLayer::new("test", &ServicePoolConfig::default());

        assert_eq!(layer.max_idle, 8 * cpus);
    }

    #[test]
    fn a_set_max_idle_is_kept() {
        let config = ServicePoolConfig {
            max_idle: Some(0),
            ..ServicePoolConfig::default()
        };

        assert_eq!(PooledLayer::new("test", &config).max_idle, 0);
    }
}
