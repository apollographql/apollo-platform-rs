use std::num::NonZeroUsize;

use apollo_configuration::configuration;

const IDLE_COPIES_PER_CPU: usize = 8;

/// Settings for a pool of reusable copies of a service.
#[non_exhaustive]
#[configuration]
pub struct ServicePoolConfig {
    /// Most idle copies of the service the pool keeps for reuse.
    ///
    /// A copy goes back to the pool as soon as its request is sent; if the pool already holds
    /// this many idle copies, it is discarded instead. `0` keeps none, so every request makes a
    /// new copy. Defaults to 8 for each CPU available to the process, counting container CPU
    /// limits.
    #[config(default = default_max_idle())]
    // The default depends on the machine, so the schema leaves it to the description rather
    // than showing the CPU count of whichever machine generated it.
    #[schemars(transform = remove_default)]
    pub max_idle: usize,
}

fn default_max_idle() -> usize {
    let cpus = std::thread::available_parallelism().map_or(1, NonZeroUsize::get);
    cpus * IDLE_COPIES_PER_CPU
}

fn remove_default(schema: &mut schemars::Schema) {
    schema.remove("default");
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
    fn max_idle_defaults_to_eight_per_cpu() {
        let cpus = std::thread::available_parallelism().unwrap().get();

        assert_eq!(parse("{}").max_idle, 8 * cpus);
    }

    #[test]
    fn max_idle_can_be_set() {
        assert_eq!(parse("max_idle: 64").max_idle, 64);
        assert_eq!(parse("max_idle: 0").max_idle, 0);
    }

    #[test]
    fn json_schema_does_not_show_a_machine_specific_default() {
        insta::assert_json_snapshot!(
            apollo_configuration::export_json_schema::<ServicePoolConfig>()
        );
    }
}
