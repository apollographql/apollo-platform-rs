//! OpenTelemetry propagator configuration.

use opentelemetry::propagation::{TextMapCompositePropagator, TextMapPropagator};
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_sdk::propagation::{BaggagePropagator, TraceContextPropagator};

pub use crate::config::propagator::{Propagator, PropagatorConfig};

impl From<&PropagatorConfig> for TextMapCompositePropagator {
    fn from(config: &PropagatorConfig) -> Self {
        TextMapCompositePropagator::new(
            config
                .composite
                .iter()
                .map(|prop| -> Box<dyn TextMapPropagator + Send + Sync> {
                    match prop {
                        Propagator::Tracecontext => Box::new(TraceContextPropagator::new()),
                        Propagator::Baggage => Box::new(BaggagePropagator::new()),
                        Propagator::Xray => Box::new(XrayPropagator::new()),
                        _ => unimplemented!("{prop:?}"),
                    }
                })
                .collect(),
        )
    }
}

impl From<PropagatorConfig> for TextMapCompositePropagator {
    fn from(config: PropagatorConfig) -> Self {
        TextMapCompositePropagator::from(&config)
    }
}

// Re-export tower types when tower feature is enabled
#[cfg(feature = "tower")]
pub use crate::tower::{
    HttpClientPropagator, HttpClientPropagatorLayer, HttpServerPropagator,
    HttpServerPropagatorLayer,
};
