//! OpenTelemetry propagator configuration and creation.

use opentelemetry::propagation::TextMapCompositePropagator;
use opentelemetry::propagation::TextMapPropagator;
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_sdk::propagation::BaggagePropagator;
use opentelemetry_sdk::propagation::TraceContextPropagator;

use crate::config::propagator::Propagator;
use crate::config::propagator::PropagatorConfig;

fn make_composite_propagator(propagators: &[Propagator]) -> TextMapCompositePropagator {
    TextMapCompositePropagator::new(
        propagators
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

pub(crate) fn make_propagator(
    config: &PropagatorConfig,
) -> impl TextMapPropagator + Send + Sync + 'static {
    make_composite_propagator(&config.composite)
}