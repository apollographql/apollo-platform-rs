use apollo_configuration::{ConfigParser, configuration};

#[configuration]
struct Config {
    value: String,
}

#[test]
fn default_options_preserve_expansion_syntax() {
    for (yaml, value) in [
        ("value: ${env.HOME}", "${env.HOME}"),
        ("value: $literal", "$literal"),
        ("value: ${unsupported.VALUE}", "${unsupported.VALUE}"),
    ] {
        let config: Config = ConfigParser::builder()
            .build()
            .unwrap()
            .parse_yaml(yaml)
            .unwrap();
        assert_eq!(config.value, value);
    }
}
