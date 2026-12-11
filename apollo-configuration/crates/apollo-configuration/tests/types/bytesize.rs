use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::ByteSize;
use indoc::indoc;

#[configuration]
struct ByteSizeConfig {
    #[config(required)]
    limit: ByteSize,
}

fn parse(yaml: &str) -> Result<ByteSizeConfig, apollo_configuration::ConfigError> {
    ConfigParser::<ByteSizeConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(yaml)
}

#[test]
fn bytesize_parses_counts_and_units() {
    for (yaml, bytes) in [
        ("limit: 1048576", 1_048_576),
        ("limit: 512KiB", 512 * 1024),
        ("limit: 10 MiB", 10 * 1024 * 1024),
        ("limit: 1.5GB", 1_500_000_000),
    ] {
        assert_eq!(parse(yaml).unwrap().limit.as_u64(), bytes, "{yaml}");
    }
}

#[test]
fn bytesize_error_message() {
    let err = parse(indoc! {r#"
        limit: lots
    "#})
    .expect_err("invalid size");
    assert_eq!(
        format!("{err}"),
        "failed to parse value: couldn't parse \"lots\" into a ByteSize, cannot parse float from empty string"
    );
}

#[test]
fn bytesize_default_value() {
    #[configuration]
    struct DefaultConfig {
        #[config(default = bytesize::ByteSize::kib(1024).into())]
        round_value: ByteSize,
        #[config(default = bytesize::ByteSize::b(1234_5678).into())]
        specific_value: ByteSize,
    }

    assert_eq!(
        DefaultConfig::default().round_value,
        bytesize::ByteSize::kib(1024).into()
    );
    assert_eq!(
        DefaultConfig::default().specific_value,
        bytesize::ByteSize::b(1234_5678).into()
    );

    let default_parsed = ConfigParser::<DefaultConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(r#"{}"#)
        .expect("should return a result");
    assert_eq!(
        default_parsed.specific_value,
        bytesize::ByteSize::b(1234_5678).into()
    );

    let schema = apollo_configuration::export_json_schema::<DefaultConfig>();
    assert_eq!(
        schema["properties"]["round_value"]["default"], "1.0 MiB",
        "round value should be emitted as human-readable"
    );
    assert_eq!(
        schema["properties"]["specific_value"]["default"], 12345678,
        "not-round value should be emitted as raw byte count"
    );
}
