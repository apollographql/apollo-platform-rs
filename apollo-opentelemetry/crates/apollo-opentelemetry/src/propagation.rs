//! OpenTelemetry propagator configuration.

pub use crate::config::propagator::{Propagator, PropagatorConfig};

// Re-export From impls when tower feature is enabled
#[cfg(feature = "tower")]
pub use crate::tower::{
    HttpClientPropagator, HttpClientPropagatorLayer, HttpServerPropagator,
    HttpServerPropagatorLayer,
};
