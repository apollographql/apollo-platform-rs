use apollo_configuration::{ConfigParser, Overridable, configuration};

#[configuration]
struct Config {
    values: Overridable<String>,
}

#[test]
fn default_is_used_only_when_no_override_exists() {
    let config: Config = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("values:\n  default: fallback\n  overrides: {chosen: replacement}\n")
        .unwrap();
    let options = config.values;
    assert_eq!(options.resolve("missing"), "fallback");
    assert_eq!(options.resolve("chosen"), "replacement");
    let serialized = serde_json::to_value(options).unwrap();
    assert_eq!(serialized["default"], "fallback");
    assert!(serialized.get("global").is_none());
}

#[test]
fn global_is_rejected_even_when_default_is_present() {
    for yaml in [
        "values: {global: old, overrides: {}}",
        "values: {default: new, global: old, overrides: {}}",
    ] {
        assert!(
            ConfigParser::<Config>::builder()
                .build()
                .unwrap()
                .parse_yaml(yaml)
                .is_err()
        );
    }
    assert!(
        serde_json::from_value::<Overridable<String>>(
            serde_json::json!({"default":"new", "global":"old", "overrides":{}})
        )
        .is_err()
    );
}
