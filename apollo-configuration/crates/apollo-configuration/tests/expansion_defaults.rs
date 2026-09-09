use apollo_configuration::{ParseYamlOptions, configuration};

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
        for options in [
            ParseYamlOptions::default(),
            ParseYamlOptions::builder().build(),
        ] {
            let config: Config = options.parse(yaml).unwrap();
            assert_eq!(config.value, value);
        }
    }
}
