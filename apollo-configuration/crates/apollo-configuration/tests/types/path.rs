use std::path::PathBuf;

use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;

#[configuration]
struct PathConfig {
    #[config(required)]
    data_dir: PathBuf,
}

#[test]
fn pathbuf_parses() {
    let config: PathConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("data_dir: /var/lib/apollo")
        .unwrap();

    assert_eq!(config.data_dir, PathBuf::from("/var/lib/apollo"));
}
