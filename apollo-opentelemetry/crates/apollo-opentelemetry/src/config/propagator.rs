//! Context propagation configuration.
//!
//! See the [propagator specification](https://opentelemetry.io/docs/specs/otel/context/api-propagators/)
//! for details on context propagation.

use apollo_configuration::configuration;
use opentelemetry::propagation::{TextMapCompositePropagator, TextMapPropagator};
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_sdk::propagation::{BaggagePropagator, TraceContextPropagator};

/// Configuration for context propagators.
#[configuration]
pub struct PropagatorConfig {
    /// List of propagators to use for context propagation.
    ///
    /// Common values: `tracecontext`, `baggage`, `b3`, `b3multi`, `jaeger`, `xray`, `ottrace`.
    pub composite: Vec<Propagator>,
}

/// Available propagator types.
///
/// See the [propagator specification](https://opentelemetry.io/docs/specs/otel/context/api-propagators/)
/// for details.
#[configuration]
#[derive(PartialEq, Eq)]
pub enum Propagator {
    /// W3C Trace Context propagator (recommended).
    Tracecontext,
    /// W3C Baggage propagator.
    Baggage,
    /// B3 single-header propagator.
    B3,
    /// B3 multi-header propagator.
    B3multi,
    /// Jaeger propagator.
    Jaeger,
    /// AWS X-Ray propagator.
    Xray,
    /// OpenTracing propagator.
    Ottrace,
}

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

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use crate::config::OpenTelemetryConfig;

    #[test]
    fn parse_propagator() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                propagator:
                  composite:
                    - tracecontext
                    - baggage
            "},
            &Default::default(),
        )
        .unwrap();

        assert_eq!(config.propagator.composite.len(), 2);
    }
}
