use std::num::NonZeroUsize;

use apollo_configuration::configuration;

const IDLE_INSTANCES_PER_CPU: usize = 8;

/// Settings for a pool of reusable instances of a service.
#[non_exhaustive]
#[configuration]
pub struct ServicePoolConfig {
    /// Most idle instances of the service the pool keeps for reuse.
    ///
    /// An instance goes back to the pool as soon as its request is sent; if the pool already
    /// holds this many idle instances, it is discarded instead. `0` keeps none, so every request
    /// makes a new instance. If unset, the pool keeps 8 for each CPU available to the process,
    /// counting container CPU limits.
    pub max_idle: Option<usize>,
}

pub(crate) fn default_max_idle() -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    cpus * IDLE_INSTANCES_PER_CPU
}

#[cfg(test)]
mod tests {
    use apollo_configuration::ConfigParser;

    use super::*;

    fn parse(yaml: &str) -> ServicePoolConfig {
        ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(yaml)
            .expect("should parse")
    }

    #[test]
    fn max_idle_is_unset_by_default() {
        assert_eq!(parse("{}").max_idle, None);
    }

    #[test]
    fn max_idle_can_be_set() {
        assert_eq!(parse("max_idle: 64").max_idle, Some(64));
        assert_eq!(parse("max_idle: 0").max_idle, Some(0));
    }

    #[test]
    fn json_schema() {
        insta::assert_json_snapshot!(
            apollo_configuration::export_json_schema::<ServicePoolConfig>()
        );
    }
}
