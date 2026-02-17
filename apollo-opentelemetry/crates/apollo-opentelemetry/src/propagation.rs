//! OpenTelemetry propagator configuration and creation.

use opentelemetry::propagation::TextMapCompositePropagator;
use opentelemetry::propagation::TextMapPropagator;
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_sdk::propagation::BaggagePropagator;
use opentelemetry_sdk::propagation::TraceContextPropagator;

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
                        // FIXME(@goto-bus-stop): Need to write our own propagators for the other
                        // supported values?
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

pub(crate) fn make_propagator(
    config: &PropagatorConfig,
) -> impl TextMapPropagator + Send + Sync + 'static {
    TextMapCompositePropagator::from(config)
}