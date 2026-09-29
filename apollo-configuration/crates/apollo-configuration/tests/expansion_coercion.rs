use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::ConfigParserBuilder;
use apollo_configuration::Configuration;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use serde_json::{Value, json};
use std::collections::HashMap;

#[configuration]
struct RouterConfig {
    concurrency: usize,
    enabled: bool,
}

fn builder<T: Configuration>(vars: &[(&str, &str)]) -> ConfigParserBuilder<T> {
    ConfigParser::builder().add_variables(MapVariables(
        vars.iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect::<HashMap<_, _>>(),
    ))
}

#[test]
fn numeric_and_boolean_fields_expand_through_the_generated_schema() {
    let config: RouterConfig = builder(&[("MAX_CONCURRENCY", "512"), ("FEATURE_FLAG", "true")])
        .build()
        .unwrap()
        .parse_yaml("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
        .expect("valid");

    assert_eq!(config.concurrency, 512);
    assert!(config.enabled);
}

#[test]
fn a_value_that_does_not_parse_as_the_declared_numeric_type_is_an_expansion_error() {
    let err = builder::<RouterConfig>(&[
        ("MAX_CONCURRENCY", "not-a-number"),
        ("FEATURE_FLAG", "true"),
    ])
    .build()
    .unwrap()
    .parse_yaml("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
    .expect_err("should fail");

    assert!(
        matches!(err, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {err:?}"
    );
}

#[test]
fn a_value_that_does_not_parse_as_the_declared_boolean_type_is_an_expansion_error() {
    let err = builder::<RouterConfig>(&[("MAX_CONCURRENCY", "512"), ("FEATURE_FLAG", "yes")])
        .build()
        .unwrap()
        .parse_yaml("concurrency: ${env.MAX_CONCURRENCY}\nenabled: ${env.FEATURE_FLAG}")
        .expect_err("should fail");

    assert!(
        matches!(err, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {err:?}"
    );
}

#[configuration]
#[derive(serde::Serialize)]
struct Timeouts {
    millis: u64,
}

#[configuration]
struct OptionalSection {
    timeouts: Option<Timeouts>,
}

#[configuration]
#[derive(serde::Serialize)]
struct DocumentedSection {
    /// Request time limits.
    timeouts: Timeouts,
}

#[configuration]
struct DefaultedSection {
    section: DocumentedSection,
}

fn draft7_nested_schema() -> Value {
    let schema = schemars::generate::SchemaSettings::draft07()
        .into_generator()
        .into_root_schema_for::<DefaultedSection>()
        .to_value();
    assert!(
        schema["properties"]["section"]["allOf"][0]["$ref"].is_string(),
        "{schema:#}"
    );
    assert!(
        schema["definitions"]["DocumentedSection"]["properties"]["timeouts"]["allOf"][0]["$ref"]
            .is_string()
    );
    schema
}

#[test]
fn nested_documented_and_defaulted_fields_expand_through_draft7_schema() {
    let config: DefaultedSection = builder(&[("TIMEOUT_MS", "250")])
        .schema(draft7_nested_schema())
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            section:
              timeouts:
                millis: ${env.TIMEOUT_MS}
        "})
        .unwrap();
    assert_eq!(config.section.timeouts.millis, 250);
}

#[test]
fn invalid_expansion_below_draft7_wrappers_reports_the_declared_type() {
    let error = builder::<DefaultedSection>(&[("TIMEOUT_MS", "invalid-private-number")])
        .schema(draft7_nested_schema())
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            section:
              timeouts:
                millis: ${env.TIMEOUT_MS}
        "})
        .unwrap_err();
    assert!(matches!(error, ConfigError::ExpansionError(_)));
    let report = format!("{:?}", miette::Report::new(error));
    assert!(report.contains("integer"), "{report}");
    assert!(!report.contains("invalid-private-number"), "{report}");
}

#[test]
fn a_field_inside_an_optional_struct_expands_through_the_generated_schema() {
    let config: OptionalSection = builder(&[("TIMEOUT_MS", "250")])
        .build()
        .unwrap()
        .parse_yaml("timeouts:\n  millis: ${env.TIMEOUT_MS}")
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
    let mode: Mode = builder(&[("TIMEOUT_MS", "250")])
        .build()
        .unwrap()
        .parse_yaml("limited:\n  millis: ${env.TIMEOUT_MS}")
        .expect("valid");

    match mode {
        Mode::Limited(timeouts) => assert_eq!(timeouts.millis, 250),
        Mode::Unlimited => panic!("expected the limited variant"),
    }
}

#[test]
fn injected_coercion_errors_report_the_input_source() {
    use apollo_configuration::provenance::Injection;
    let error = builder::<RouterConfig>(&[("BAD", "private-invalid-number")])
        .inject([Injection::env(
            &["concurrency"],
            serde_json::json!("${env.BAD}"),
            "APOLLO_CONCURRENCY",
        )])
        .build()
        .unwrap()
        .parse_yaml("concurrency: 1")
        .unwrap_err();
    let report = format!("{:?}", miette::Report::new(error));
    assert!(report.contains("APOLLO_CONCURRENCY"), "{report}");
    assert!(report.contains("integer"), "{report}");
    assert!(!report.contains("private-invalid-number"), "{report}");
}

#[test]
fn supplied_draft7_schema_resolves_local_json_pointers() {
    let config: RouterConfig = builder(&[("COUNT", "42")])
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
        .build()
        .unwrap()
        .parse_yaml("concurrency: ${env.COUNT}")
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
    let config: Unconstrained = builder(&[("COUNT", "0042")])
        .schema(serde_json::json!({
            "anyOf": [
                {"type": "object", "properties": {"count": {"type": "integer"}}},
                {}
            ]
        }))
        .build()
        .unwrap()
        .parse_yaml("count: ${env.COUNT}")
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
    ConfigParser::builder()
        .add_variables(MapVariables(HashMap::from([("N".into(), "4".into())])))
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(yaml)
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
    let config: NumericProperty = builder(&[("N", "4")])
        .build()
        .unwrap()
        .parse_yaml("'0': ${env.N}")
        .unwrap();
    assert_eq!(config.count, 4);
}

#[configuration]
struct TupleConfig {
    #[config(skip_validate)]
    values: (usize, bool),
}

#[test]
fn tuple_uses_its_generated_schema() {
    let config: TupleConfig = builder(&[("N", "4"), ("B", "true")])
        .build()
        .unwrap()
        .parse_yaml("values: ['${env.N}', '${env.B}']")
        .unwrap();
    assert_eq!(config.values, (4, true));
}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq, Eq)]
enum IntegerOrText {
    #[config(default)]
    Integer(usize),
    Text(String),
}

#[configuration]
struct UntaggedConfig {
    value: IntegerOrText,
}

#[test]
fn untagged_integer_or_string_preserves_expanded_text() {
    let config: UntaggedConfig = builder(&[("VALUE", "0042")])
        .build()
        .unwrap()
        .parse_yaml("value: ${env.VALUE}")
        .unwrap();
    assert_eq!(config.value, IntegerOrText::Text("0042".into()));
}

#[test]
fn untagged_integer_or_string_takes_numeric_text_as_the_integer() {
    let config: UntaggedConfig = builder(&[("VALUE", "42")])
        .build()
        .unwrap()
        .parse_yaml("value: ${env.VALUE}")
        .unwrap();
    assert_eq!(config.value, IntegerOrText::Integer(42));
}

#[test]
fn untagged_integer_or_string_keeps_text_yaml_reads_as_another_type() {
    for text in ["true", "", "~", "1.5"] {
        let config: UntaggedConfig = builder(&[("VALUE", text)])
            .build()
            .unwrap()
            .parse_yaml("value: ${env.VALUE}")
            .unwrap();
        assert_eq!(config.value, IntegerOrText::Text(text.into()), "{text:?}");
    }
}

#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum TaggedValue {
    #[config(default)]
    Integer {
        value: usize,
    },
    Text {
        value: String,
    },
}

#[test]
fn tagged_string_variant_preserves_expanded_text() {
    let config: TaggedValue = builder(&[("VALUE", "0042")])
        .build()
        .unwrap()
        .parse_yaml("kind: text\nvalue: ${env.VALUE}")
        .unwrap();
    assert_eq!(
        config,
        TaggedValue::Text {
            value: "0042".into()
        }
    );
}

#[test]
fn tag_does_not_select_a_coercion_type() {
    let parser = builder::<TaggedValue>(&[("VALUE", "0042")])
        .build()
        .unwrap();
    let literal = parser.parse_yaml("kind: integer\nvalue: 42").unwrap();
    assert_eq!(literal, TaggedValue::Integer { value: 42 });

    let error = parser
        .parse_yaml("kind: integer\nvalue: ${env.VALUE}")
        .unwrap_err();
    assert!(matches!(error, ConfigError::ValidationError(_)));
}

#[configuration]
struct IntegerKeyedConfig {
    #[config(skip_validate)]
    counts: HashMap<u32, i32>,
    #[config(skip_validate)]
    values: HashMap<u32, Value>,
}

#[test]
fn integer_keyed_map_values_expand_through_their_pattern_schema() {
    // `schemars` describes these maps with `patternProperties` alone.
    let config: IntegerKeyedConfig = builder(&[("N", "4")])
        .build()
        .unwrap()
        .parse_yaml("counts:\n  '1': ${env.N}\nvalues:\n  '1': ${env.N}")
        .unwrap();
    assert_eq!(config.counts[&1], 4);
    assert_eq!(config.values[&1], json!(4));
}

#[test]
fn an_enumeration_without_a_type_is_reported_by_schema_validation() {
    let error = builder::<SchemaConfig>(&[("V", "x")])
        .schema(json!({ "type": "object", "properties": { "value": { "enum": [1, 2] } } }))
        .build()
        .unwrap()
        .parse_yaml("value: ${env.V}")
        .unwrap_err();
    assert!(
        matches!(error, ConfigError::ValidationError(_)),
        "expected a validation error, got {error:?}"
    );
}

#[configuration]
struct FreeFormConfig {
    #[config(skip_validate)]
    values: HashMap<String, Value>,
    labels: HashMap<String, String>,
}

#[test]
fn free_form_values_resolve_like_yaml_while_string_values_stay_strings() {
    let config: FreeFormConfig = builder(&[("SIZE", "50"), ("DRAFTS", "false"), ("HOST", "api")])
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            values:
              pageSize: ${env.SIZE}
              includeDrafts: ${env.DRAFTS}
              url: http://${env.HOST}:4000
            labels:
              size: ${env.SIZE}
        "})
        .unwrap();
    assert_eq!(config.values["pageSize"], json!(50));
    assert_eq!(config.values["includeDrafts"], json!(false));
    assert_eq!(config.values["url"], json!("http://api:4000"));
    assert_eq!(config.labels["size"], "50");
}

fn parse_value_with_schema(yaml: &str, schema: Value) -> Value {
    builder::<SchemaConfig>(&[("V", "50")])
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .expect("valid")
        .value
}

#[test]
fn a_dynamic_reference_keeps_the_expanded_text_while_an_unconstrained_position_resolves_it() {
    let dynamic = parse_value_with_schema(
        "value: ${env.V}",
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": { "value": { "$dynamicRef": "#text" } },
            "$defs": { "Text": { "$dynamicAnchor": "text", "type": "string" } }
        }),
    );
    assert_eq!(dynamic, json!("50"));

    let unconstrained = parse_value_with_schema(
        "value: ${env.V}",
        json!({ "type": "object", "properties": { "value": {} } }),
    );
    assert_eq!(unconstrained, json!(50));
}

#[test]
fn an_enclosing_all_of_constraint_keeps_the_expanded_text() {
    let value = parse_value_with_schema(
        "value: ${env.V}",
        json!({
            "type": "object",
            "properties": { "value": {} },
            "allOf": [{ "properties": { "value": { "enum": ["50"] } } }]
        }),
    );
    assert_eq!(value, json!("50"));
}

#[test]
fn a_declared_type_beside_a_union_that_admits_it_converts_and_validates() {
    for combinator in ["anyOf", "oneOf"] {
        for value in [
            json!({
                "type": "integer",
                combinator: [{ "type": "integer" }, { "type": "string" }]
            }),
            json!({
                "type": "integer",
                combinator: [{ "type": "number" }, { "type": "string" }]
            }),
            json!({ "allOf": [
                { "type": "integer" },
                { combinator: [{ "type": "integer" }, { "type": "string" }] }
            ] }),
        ] {
            let config = builder::<SchemaConfig>(&[("V", "42")])
                .schema(json!({ "type": "object", "properties": { "value": value } }))
                .build()
                .unwrap()
                .parse_yaml("value: ${env.V}")
                .unwrap_or_else(|error| panic!("{value}: {error:?}"));
            assert_eq!(config.value, json!(42), "{value}");
        }
    }
}

#[test]
fn a_field_below_a_dynamic_reference_keeps_the_expanded_text() {
    let value = parse_value_with_schema(
        "value: { label: '${env.V}' }",
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": { "value": { "$dynamicRef": "#labelled" } },
            "$defs": {
                "Labelled": {
                    "$dynamicAnchor": "labelled",
                    "type": "object",
                    "properties": { "label": { "type": "string" } }
                }
            }
        }),
    );
    assert_eq!(value, json!({ "label": "50" }));
}
