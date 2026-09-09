use apollo_configuration::ConfigError;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use serde_json::{Value, json};
use std::collections::HashMap;

#[configuration]
struct RouterConfig {
    concurrency: usize,
    enabled: bool,
}

fn options(vars: &[(&str, &str)]) -> ParseYamlOptions {
    ParseYamlOptions::default().variables(MapVariables(
        vars.iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect::<HashMap<_, _>>(),
    ))
}

#[test]
fn numeric_and_boolean_fields_expand_through_the_generated_schema() {
    let config: RouterConfig = options(&[("MAX_CONCURRENCY", "512"), ("FEATURE_FLAG", "true")])
        .parse("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
        .expect("valid");

    assert_eq!(config.concurrency, 512);
    assert!(config.enabled);
}

#[test]
fn a_value_that_does_not_parse_as_the_declared_numeric_type_is_an_expansion_error() {
    let err = options(&[
        ("MAX_CONCURRENCY", "not-a-number"),
        ("FEATURE_FLAG", "true"),
    ])
    .parse::<RouterConfig>("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
    .expect_err("should fail");

    assert!(
        matches!(err, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {err:?}"
    );
}

#[test]
fn a_value_that_does_not_parse_as_the_declared_boolean_type_is_an_expansion_error() {
    let err = options(&[("MAX_CONCURRENCY", "512"), ("FEATURE_FLAG", "yes")])
        .parse::<RouterConfig>("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
        .expect_err("should fail");

    assert!(
        matches!(err, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {err:?}"
    );
}

#[configuration]
struct Timeouts {
    millis: u64,
}

#[configuration]
struct OptionalSection {
    timeouts: Option<Timeouts>,
}

#[test]
fn a_field_inside_an_optional_struct_expands_through_the_generated_schema() {
    let config: OptionalSection = options(&[("TIMEOUT_MS", "250")])
        .parse("timeouts:\n  millis: ${env.TIMEOUT_MS}")
        .expect("valid");

    assert_eq!(config.timeouts.expect("present").millis, 250);
}

#[configuration]
enum Mode {
    #[config(default)]
    Limited(Timeouts),
    Unlimited,
}

#[test]
fn a_field_inside_an_enum_variant_expands_through_the_generated_schema() {
    let mode: Mode = options(&[("TIMEOUT_MS", "250")])
        .parse("limited:\n  millis: ${env.TIMEOUT_MS}")
        .expect("valid");

    match mode {
        Mode::Limited(timeouts) => assert_eq!(timeouts.millis, 250),
        Mode::Unlimited => panic!("expected the limited variant"),
    }
}

#[test]
fn injected_coercion_errors_report_the_input_source() {
    use apollo_configuration::provenance::Injection;
    let error = options(&[("BAD", "private-invalid-number")])
        .inject([Injection::env(
            &["concurrency"],
            serde_json::json!("${env.BAD}"),
            "APOLLO_CONCURRENCY",
        )])
        .parse::<RouterConfig>("concurrency: 1")
        .unwrap_err();
    let report = format!("{:?}", miette::Report::new(error));
    assert!(report.contains("APOLLO_CONCURRENCY"), "{report}");
    assert!(report.contains("integer"), "{report}");
    assert!(!report.contains("private-invalid-number"), "{report}");
}

#[test]
fn supplied_draft7_schema_resolves_local_json_pointers() {
    let config: RouterConfig = options(&[("COUNT", "42")])
        .schema(serde_json::json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "$ref": "#/definitions/Root",
            "definitions": {
                "Root": {
                    "type": "object",
                    "properties": {"concurrency": {"$ref": "#/definitions/Count~1Type"}}
                },
                "Count/Type": {"type": "integer"}
            }
        }))
        .parse("concurrency: ${env.COUNT}")
        .unwrap();
    assert_eq!(config.concurrency, 42);
}

#[configuration]
struct Unconstrained {
    #[config(skip_validate)]
    count: serde_json::Value,
}

#[test]
fn an_unconstrained_alternative_preserves_expanded_text() {
    let config: Unconstrained = options(&[("COUNT", "0042")])
        .schema(serde_json::json!({
            "anyOf": [
                {"type": "object", "properties": {"count": {"type": "integer"}}},
                {}
            ]
        }))
        .parse("count: ${env.COUNT}")
        .unwrap();
    assert_eq!(config.count, serde_json::json!("0042"));
}

#[configuration]
struct SchemaConfig {
    #[config(skip_validate)]
    value: Value,
}

fn parse_with_schema(
    yaml: &str,
    schema: Value,
) -> Result<SchemaConfig, apollo_configuration::ConfigError> {
    ParseYamlOptions::default()
        .variables(MapVariables(HashMap::from([("N".into(), "4".into())])))
        .schema(schema)
        .parse(yaml)
}

#[test]
fn numeric_property_name() {
    let result = parse_with_schema(
        "value: {'0': '${env.N}'}",
        json!({
            "type": "object", "properties": {"value": {
                "type": "object", "properties": {"0": {"type": "integer"}}
            }}
        }),
    )
    .expect("numeric object keys should retain their property schema");
    assert_eq!(result.value, json!({"0": 4}));
}

#[test]
fn tuple_item() {
    let result = parse_with_schema(
        "value: ['${env.N}']",
        json!({
            "type": "object", "properties": {"value": {
                "type": "array", "prefixItems": [{"type": "integer"}], "items": false
            }}
        }),
    )
    .expect("tuple items should use their positional schema");
    assert_eq!(result.value, json!([4]));
}

#[test]
fn same_kind_with_different_constraints() {
    let result = parse_with_schema(
        "value: '${env.N}'",
        json!({
            "anyOf": [
                {"type": "object", "properties": {"value": {"type": "integer", "minimum": 1}}},
                {"type": "object", "properties": {"value": {"type": "integer", "maximum": 10}}}
            ]
        }),
    )
    .expect("both alternatives require integer coercion");
    assert_eq!(result.value, json!(4));
}

#[configuration]
struct NumericProperty {
    #[serde(rename = "0")]
    count: usize,
}

#[test]
fn numeric_property_uses_its_generated_schema() {
    let config: NumericProperty = options(&[("N", "4")]).parse("'0': ${env.N}").unwrap();
    assert_eq!(config.count, 4);
}

#[configuration]
struct TupleConfig {
    #[config(skip_validate)]
    values: (usize, bool),
}

#[test]
fn tuple_uses_its_generated_schema() {
    let config: TupleConfig = options(&[("N", "4"), ("B", "true")])
        .parse("values: ['${env.N}', '${env.B}']")
        .unwrap();
    assert_eq!(config.values, (4, true));
}
