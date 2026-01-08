//! Context propagator configuration.
//!
//! Propagators enable distributed tracing by extracting and injecting trace
//! context across process boundaries.

use apollo_configuration::configuration;

/// Propagator configuration following the OpenTelemetry configuration file format.
#[configuration]
pub struct PropagatorConfig {
    /// List of propagators to use in a composite propagator.
    ///
    /// Supported propagators:
    /// - `tracecontext` - W3C Trace Context (recommended, default)
    /// - `baggage` - W3C Baggage for custom context
    /// - `b3` - Zipkin B3 single-header format
    /// - `b3multi` - Zipkin B3 multi-header format
    /// - `jaeger` - Jaeger native format
    /// - `xray` - AWS X-Ray format
    /// - `datadog` - Datadog native format
    #[config(default = vec![Propagator::Tracecontext, Propagator::Baggage])]
    pub composite: Vec<Propagator>,
}

/// Context propagation format.
#[configuration]
#[derive(Copy, PartialEq, Eq, Hash)]
pub enum Propagator {
    /// W3C Trace Context (recommended, default).
    Tracecontext,
    /// W3C Baggage for custom context.
    Baggage,
    /// Zipkin B3 single-header format.
    B3,
    /// Zipkin B3 multi-header format.
    #[serde(rename = "b3multi")]
    B3multi,
    /// Jaeger native format.
    Jaeger,
    /// AWS X-Ray format.
    Xray,
    /// Datadog native format.
    Datadog,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_composite_propagators() {
        let yaml = r#"
composite:
  - tracecontext
  - baggage
"#;
        let config: PropagatorConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.composite.len(), 2);
        assert_eq!(config.composite[0], Propagator::Tracecontext);
        assert_eq!(config.composite[1], Propagator::Baggage);
    }

    #[test]
    fn parses_all_propagator_types() {
        let yaml = r#"
composite:
  - tracecontext
  - baggage
  - b3
  - b3multi
  - jaeger
  - xray
  - datadog
"#;
        let config: PropagatorConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.composite.len(), 7);
        assert_eq!(config.composite[0], Propagator::Tracecontext);
        assert_eq!(config.composite[1], Propagator::Baggage);
        assert_eq!(config.composite[2], Propagator::B3);
        assert_eq!(config.composite[3], Propagator::B3multi);
        assert_eq!(config.composite[4], Propagator::Jaeger);
        assert_eq!(config.composite[5], Propagator::Xray);
        assert_eq!(config.composite[6], Propagator::Datadog);
    }

    #[test]
    fn default_propagators() {
        let yaml = r#"{}"#;
        let config: PropagatorConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.composite.len(), 2);
        assert_eq!(config.composite[0], Propagator::Tracecontext);
        assert_eq!(config.composite[1], Propagator::Baggage);
    }

    #[test]
    fn empty_propagators() {
        let yaml = r#"
composite: []
"#;
        let config: PropagatorConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.composite.is_empty());
    }
}
