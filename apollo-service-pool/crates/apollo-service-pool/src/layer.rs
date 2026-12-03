use tower::Layer;

use crate::Pooled;
use crate::ServicePoolConfig;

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
    pub fn new(name: &'static str, config: &ServicePoolConfig) -> Self {
        Self {
            name,
            max_idle: config.max_idle,
        }
    }
}

impl<S> Layer<S> for PooledLayer {
    type Service = Pooled<S>;

    fn layer(&self, service: S) -> Self::Service {
        Pooled::new(self.name, self.max_idle, service)
    }
}
