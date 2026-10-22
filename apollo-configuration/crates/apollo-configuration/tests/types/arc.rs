use std::sync::Arc;

use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Duration;

#[configuration]
struct DurationConfig {
    #[config(required)]
    timeout: Duration,
}

#[configuration]
struct ArcConfig {
    #[config(required)]
    shared: Arc<DurationConfig>,
}

#[test]
fn arc_config_parses() {
    let config: ArcConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        shared:
          timeout: 20s
        "#,
        )
        .unwrap();

    assert_eq!(*config.shared.timeout, std::time::Duration::from_secs(20));
}

#[configuration]
struct ArcStrConfig {
    #[config(required)]
    names: Vec<Arc<str>>,
}

#[test]
fn arc_str_in_vec_parses() {
    let config: ArcStrConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("names: [apollo, router]")
        .unwrap();

    assert_eq!(&*config.names[1], "router");
}
