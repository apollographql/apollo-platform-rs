//! Context propagation configuration.
//!
//! See the [propagator specification](https://opentelemetry.io/docs/specs/otel/context/api-propagators/)
//! for details on context propagation.

use apollo_configuration::configuration;

/// Configuration for context propagators.
#[configuration]
pub(crate) struct PropagatorConfig {
    /// List of propagators to use for context propagation.
    ///
    /// Common values: `tracecontext`, `baggage`, `b3`, `b3multi`, `jaeger`, `xray`, `ottrace`.
    pub(crate) composite: Vec<Propagator>,
}

/// Available propagator types.
///
/// See the [propagator specification](https://opentelemetry.io/docs/specs/otel/context/api-propagators/)
/// for details.
#[configuration]
#[derive(PartialEq, Eq)]
pub(crate) enum Propagator {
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

        let propagator = config.propagator.unwrap();
        assert_eq!(propagator.composite.len(), 2);
    }
}
