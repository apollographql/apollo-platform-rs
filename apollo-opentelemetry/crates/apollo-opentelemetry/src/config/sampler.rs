//! Sampler configuration for trace sampling.
//!
//! Samplers determine which traces are recorded and exported.

use apollo_configuration::configuration;
use opentelemetry_sdk::trace::Sampler;

/// Sampler configuration following the OpenTelemetry configuration file format.
///
/// The sampler determines which spans are recorded and exported.
#[configuration]
pub enum SamplerConfig {
    /// Always sample all spans.
    AlwaysOn,

    /// Never sample any spans.
    AlwaysOff,

    /// Sample a percentage of traces based on trace ID.
    TraceIdRatioBased(TraceIdRatioSamplerConfig),

    /// Make sampling decisions based on the parent span's decision.
    ParentBased(ParentBasedSamplerConfig),
}

impl Default for SamplerConfig {
    fn default() -> Self {
        Self::ParentBased(ParentBasedSamplerConfig::default())
    }
}

/// Trace ID ratio-based sampler configuration.
#[configuration]
pub struct TraceIdRatioSamplerConfig {
    /// Sampling ratio between 0.0 (no sampling) and 1.0 (all sampling).
    #[config(default = 1.0, skip_validate)]
    pub ratio: f64,
}

/// Parent-based sampler configuration.
///
/// Makes sampling decisions based on the parent span's sampling decision.
#[configuration]
pub struct ParentBasedSamplerConfig {
    /// Sampler to use when there is no parent span (root spans).
    #[config(default)]
    pub root: RootSamplerConfig,

    /// Sampler to use when the remote parent is sampled.
    /// Defaults to always_on if not specified.
    pub remote_parent_sampled: Option<RootSamplerConfig>,

    /// Sampler to use when the remote parent is not sampled.
    /// Defaults to always_off if not specified.
    pub remote_parent_not_sampled: Option<RootSamplerConfig>,

    /// Sampler to use when the local parent is sampled.
    /// Defaults to always_on if not specified.
    pub local_parent_sampled: Option<RootSamplerConfig>,

    /// Sampler to use when the local parent is not sampled.
    /// Defaults to always_off if not specified.
    pub local_parent_not_sampled: Option<RootSamplerConfig>,
}

/// Root sampler configuration (non-recursive samplers only).
///
/// Used within parent_based to avoid infinite recursion.
#[configuration]
pub enum RootSamplerConfig {
    /// Always sample all spans.
    #[config(default)]
    AlwaysOn,

    /// Never sample any spans.
    AlwaysOff,

    /// Sample a percentage of traces based on trace ID.
    TraceIdRatioBased(TraceIdRatioSamplerConfig),
}

impl From<&SamplerConfig> for Sampler {
    fn from(config: &SamplerConfig) -> Self {
        match config {
            SamplerConfig::AlwaysOn => Sampler::AlwaysOn,
            SamplerConfig::AlwaysOff => Sampler::AlwaysOff,
            SamplerConfig::TraceIdRatioBased(ratio_config) => {
                Sampler::TraceIdRatioBased(ratio_config.ratio)
            }
            SamplerConfig::ParentBased(parent_config) => {
                let root: Sampler = (&parent_config.root).into();
                Sampler::ParentBased(Box::new(root))
            }
        }
    }
}

impl From<&RootSamplerConfig> for Sampler {
    fn from(config: &RootSamplerConfig) -> Self {
        match config {
            RootSamplerConfig::AlwaysOn => Sampler::AlwaysOn,
            RootSamplerConfig::AlwaysOff => Sampler::AlwaysOff,
            RootSamplerConfig::TraceIdRatioBased(ratio_config) => {
                Sampler::TraceIdRatioBased(ratio_config.ratio)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::parse_yaml;

    #[test]
    fn parses_always_on() {
        let config: SamplerConfig = parse_yaml("always_on", &Default::default()).unwrap();
        assert!(matches!(config, SamplerConfig::AlwaysOn));
    }

    #[test]
    fn parses_always_off() {
        let config: SamplerConfig = parse_yaml("always_off", &Default::default()).unwrap();
        assert!(matches!(config, SamplerConfig::AlwaysOff));
    }

    #[test]
    fn parses_trace_id_ratio() {
        let yaml = r#"
trace_id_ratio_based:
  ratio: 0.1
"#;
        let config: SamplerConfig = parse_yaml(yaml, &Default::default()).unwrap();
        match config {
            SamplerConfig::TraceIdRatioBased(ratio_config) => {
                assert!((ratio_config.ratio - 0.1).abs() < f64::EPSILON);
            }
            _ => panic!("Expected TraceIdRatioBased"),
        }
    }

    #[test]
    fn parses_parent_based_simple() {
        let yaml = r#"
parent_based:
  root:
    trace_id_ratio_based:
      ratio: 0.1
"#;
        let config: SamplerConfig = parse_yaml(yaml, &Default::default()).unwrap();
        match config {
            SamplerConfig::ParentBased(parent_config) => match &parent_config.root {
                RootSamplerConfig::TraceIdRatioBased(ratio_config) => {
                    assert!((ratio_config.ratio - 0.1).abs() < f64::EPSILON);
                }
                _ => panic!("Expected TraceIdRatioBased root"),
            },
            _ => panic!("Expected ParentBased"),
        }
    }

    #[test]
    fn parses_parent_based_full() {
        let yaml = r#"
parent_based:
  root:
    trace_id_ratio_based:
      ratio: 0.1
  remote_parent_sampled: always_on
  remote_parent_not_sampled: always_off
  local_parent_sampled: always_on
  local_parent_not_sampled: always_off
"#;
        let config: SamplerConfig = parse_yaml(yaml, &Default::default()).unwrap();
        match config {
            SamplerConfig::ParentBased(parent_config) => {
                assert!(matches!(
                    parent_config.remote_parent_sampled,
                    Some(RootSamplerConfig::AlwaysOn)
                ));
                assert!(matches!(
                    parent_config.remote_parent_not_sampled,
                    Some(RootSamplerConfig::AlwaysOff)
                ));
            }
            _ => panic!("Expected ParentBased"),
        }
    }

    #[test]
    fn default_sampler() {
        let config = SamplerConfig::default();
        assert!(matches!(config, SamplerConfig::ParentBased(_)));
    }

    #[test]
    fn converts_to_otel_sampler() {
        let config = SamplerConfig::TraceIdRatioBased(TraceIdRatioSamplerConfig { ratio: 0.5 });
        let sampler: Sampler = (&config).into();
        assert!(matches!(sampler, Sampler::TraceIdRatioBased(_)));
    }
}
