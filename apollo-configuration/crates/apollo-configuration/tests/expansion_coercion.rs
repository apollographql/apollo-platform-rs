use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::ConfigParserBuilder;
use apollo_configuration::Configuration;
use apollo_configuration::Draft;
use apollo_configuration::configuration;
use apollo_configuration::expansion::MapVariables;
use apollo_redaction::Redacted;
use serde_json::{Value, json};
use std::collections::HashMap;

mod common;
use common::print_miette;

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
    // Including text YAML reads as another type: the alternatives disagree, so the text stays.
    for text in ["0042", "true", "", "~", "1.5"] {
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
struct TextPositions {
    name: String,
    labels: HashMap<String, String>,
    tagged: TaggedValue,
    small_or_text: SmallOrText,
}

#[configuration]
#[serde(untagged)]
#[derive(PartialEq, Eq)]
enum SmallOrText {
    #[config(default)]
    Small(u8),
    Text(String),
}

#[test]
fn a_number_where_the_schema_needs_text_stays_text() {
    let config: TextPositions = builder(&[("N", "42"), ("LARGE", "300")])
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            name: ${env.N}
            labels: {team: '${env.N}'}
            tagged: {kind: text, value: '${env.N}'}
            small_or_text: ${env.LARGE}
        "})
        .unwrap();
    assert_eq!(config.name, "42");
    assert_eq!(config.labels["team"], "42");
    assert_eq!(config.tagged, TaggedValue::Text { value: "42".into() });
    assert_eq!(config.small_or_text, SmallOrText::Text("300".into()));
}

#[test]
fn an_unconstrained_position_resolves_like_yaml() {
    let parser = builder::<Unconstrained>(&[
        ("N", "42"),
        ("B", "True"),
        ("Z", "0042"),
        ("E", ""),
        ("T", "~"),
    ])
    .build()
    .unwrap();
    for (text, expected) in [
        ("${env.N}", json!(42)),
        ("${env.B}", json!(true)),
        ("${env.Z}", json!("0042")),
        ("${env.E}", json!(null)),
        ("${env.T}", json!(null)),
    ] {
        let config = parser.parse_yaml(&format!("count: {text}")).unwrap();
        assert_eq!(config.count, expected, "{text}");
    }
}

#[test]
fn a_position_that_only_reaches_a_reference_cycle_resolves_like_yaml() {
    let result = parse_with_schema(
        "value: ${env.N}",
        json!({
            "$defs": {"Loop": {"$ref": "#/$defs/Loop"}},
            "properties": {"value": {"$ref": "#/$defs/Loop"}}
        }),
    )
    .unwrap();
    assert_eq!(result.value, json!(4));
}

#[configuration]
struct OptionalPort {
    port: Option<u16>,
}

#[test]
fn an_optional_number_that_does_not_parse_is_an_expansion_error() {
    let parser = builder::<OptionalPort>(&[("PORT", "8080"), ("BAD", "abc")])
        .build()
        .unwrap();
    assert_eq!(
        parser.parse_yaml("port: ${env.PORT}").unwrap().port,
        Some(8080)
    );
    let error = parser.parse_yaml("port: ${env.BAD}").unwrap_err();
    assert!(
        matches!(error, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {error:?}"
    );
}

#[configuration]
struct LargeInteger {
    value: u64,
}

#[test]
fn a_literal_integer_above_i64_max_parses_exactly() {
    let parser = builder::<LargeInteger>(&[]).build().unwrap();
    for (yaml, expected) in [
        ("value: 9223372036854775809", 9_223_372_036_854_775_809),
        ("value: 18446744073709551615", u64::MAX),
    ] {
        assert_eq!(parser.parse_yaml(yaml).unwrap().value, expected, "{yaml}");
    }
}

#[test]
fn an_integer_above_i64_max_expands_exactly() {
    let config: LargeInteger = builder(&[("N", "9223372036854775809")])
        .build()
        .unwrap()
        .parse_yaml("value: ${env.N}")
        .unwrap();
    assert_eq!(config.value, 9_223_372_036_854_775_809);
}

#[configuration]
struct TextPair {
    first: String,
    second: String,
}

#[configuration]
struct TextsAndCount {
    first: String,
    second: String,
    count: u32,
}

#[configuration]
struct OptionalSections {
    pair: Option<TextPair>,
    mixed: Option<TextsAndCount>,
}

#[test]
fn several_numbers_in_one_optional_object_that_needs_text_stay_text() {
    let config: OptionalSections = builder(&[("N", "42")])
        .build()
        .unwrap()
        .parse_yaml(indoc::indoc! {"
            pair: {first: '${env.N}', second: '${env.N}'}
            mixed: {first: '${env.N}', second: '${env.N}', count: '${env.N}'}
        "})
        .unwrap();
    let pair = config.pair.unwrap();
    assert_eq!((pair.first.as_str(), pair.second.as_str()), ("42", "42"));
    let mixed = config.mixed.unwrap();
    assert_eq!(
        (mixed.first.as_str(), mixed.second.as_str(), mixed.count),
        ("42", "42", 42)
    );
}

#[configuration]
struct NumericInner {
    value: u32,
}

#[configuration]
struct OptionalNumeric {
    section: Option<NumericInner>,
}

#[test]
fn a_number_inside_an_optional_object_parses_like_a_declared_integer() {
    let parser = builder::<OptionalNumeric>(&[("N", "0042"), ("BAD", "abc")])
        .build()
        .unwrap();
    let config = parser.parse_yaml("section: {value: '${env.N}'}").unwrap();
    assert_eq!(config.section.unwrap().value, 42);

    let error = parser
        .parse_yaml("section: {value: '${env.BAD}'}")
        .unwrap_err();
    assert!(
        matches!(error, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {error:?}"
    );
}

#[configuration]
#[serde(tag = "kind")]
#[derive(PartialEq, Eq)]
enum Choice {
    #[config(default)]
    Text {
        first: String,
        second: String,
    },
    Number {
        first: u32,
        second: u32,
    },
    Mixed {
        count: u32,
        label: String,
    },
    Labels {
        count: String,
        label: String,
    },
}

/// A field another variant declares with a different type keeps its text whatever the tag: `text`
/// and `labels` load, while `mixed` and `number` are reported by schema validation.
#[test]
fn a_tag_does_not_choose_the_type_of_a_field_variants_declare_differently() {
    let parser = builder::<Choice>(&[("N", "42")]).build().unwrap();
    assert_eq!(
        parser
            .parse_yaml("kind: text\nfirst: ${env.N}\nsecond: ${env.N}")
            .unwrap(),
        Choice::Text {
            first: "42".into(),
            second: "42".into(),
        }
    );
    assert_eq!(
        parser
            .parse_yaml("kind: labels\ncount: ${env.N}\nlabel: ${env.N}")
            .unwrap(),
        Choice::Labels {
            count: "42".into(),
            label: "42".into(),
        }
    );
    for yaml in [
        "kind: mixed\ncount: ${env.N}\nlabel: ${env.N}",
        "kind: number\nfirst: ${env.N}\nsecond: ${env.N}",
    ] {
        let error = parser.parse_yaml(yaml).unwrap_err();
        assert!(
            matches!(error, ConfigError::ValidationError(_)),
            "{yaml}: expected a schema validation error, got {error:?}"
        );
    }
}

#[configuration]
struct Settings {
    #[config(skip_validate)]
    settings: Value,
}

fn parse_settings(schema: Value, yaml: &str) -> Value {
    builder::<Settings>(&[("K", "text"), ("N", "42"), ("T", "true")])
        .schema(json!({"type": "object", "properties": {"settings": schema}}))
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .unwrap_or_else(|error| panic!("{yaml}: {error:?}"))
        .settings
}

/// `value` is declared as text only when `kind` is `text`. Checking whether `value` is unconstrained
/// must leave `kind` as it is, so an expanded `kind` selects the branch just as a literal one does.
#[test]
fn a_type_that_depends_on_an_expanded_value_is_read_with_that_value_in_place() {
    let conditional = json!({
        "type": "object",
        "properties": {"kind": {"type": "string"}},
        "if": {"properties": {"kind": {"const": "text"}}},
        "then": {"properties": {"value": {"type": "string"}}}
    });
    let dependent = json!({
        "type": "object",
        "properties": {"kind": {"type": "string"}},
        "dependentSchemas": {"kind": {
            "if": {"properties": {"kind": {"const": "text"}}},
            "then": {"properties": {"value": {"type": "string"}}}
        }}
    });
    for schema in [conditional, dependent] {
        for yaml in [
            "settings: {kind: text, value: '${env.N}'}",
            "settings: {kind: '${env.K}', value: '${env.N}'}",
            "settings: {value: '${env.N}', kind: '${env.K}'}",
        ] {
            assert_eq!(
                parse_settings(schema.clone(), yaml),
                json!({"kind": "text", "value": "42"}),
                "{schema} with {yaml}"
            );
        }
    }
}

/// `port` is declared as an integer only when `enabled` is `true`. An expanded `enabled` converts to
/// the boolean first, so `port` is read with it in place and converts just as with a literal `true`.
#[test]
fn a_type_that_depends_on_a_converted_value_is_read_with_the_converted_value_in_place() {
    let schema = json!({
        "type": "object",
        "properties": {"enabled": {"type": "boolean"}},
        "if": {"properties": {"enabled": {"const": true}}},
        "then": {"properties": {"port": {"type": "integer"}}}
    });
    for yaml in [
        "settings: {enabled: true, port: 42}",
        "settings: {enabled: true, port: '${env.N}'}",
        "settings: {enabled: '${env.T}', port: '${env.N}'}",
        "settings: {port: '${env.N}', enabled: '${env.T}'}",
    ] {
        assert_eq!(
            parse_settings(schema.clone(), yaml),
            json!({"enabled": true, "port": 42}),
            "{yaml}"
        );
    }
}

/// `port` is declared as text when `enabled` is `true` and as an integer otherwise. The first
/// validation sees the text `"true"`, so `else` applies and `port` converts to `42`. Reading again
/// only types text that was accepted and never undoes a conversion, so once `enabled` is `true`
/// the expansion is reported by schema validation, while the literal `true` keeps `"42"`.
#[test]
fn a_conversion_is_not_undone_when_a_converted_value_changes_the_branch() {
    let schema = json!({
        "type": "object",
        "properties": {"enabled": {"type": "boolean"}},
        "if": {"properties": {"enabled": {"const": true}}},
        "then": {"properties": {"port": {"type": "string"}}},
        "else": {"properties": {"port": {"type": "integer"}}}
    });
    assert_eq!(
        parse_settings(
            schema.clone(),
            "settings: {enabled: true, port: '${env.N}'}"
        ),
        json!({"enabled": true, "port": "42"})
    );
    for yaml in [
        "settings: {enabled: '${env.T}', port: '${env.N}'}",
        "settings: {port: '${env.N}', enabled: '${env.T}'}",
    ] {
        assert!(
            matches!(
                parse_settings_with(schema.clone(), &[("N", "42"), ("T", "true")], yaml),
                Err(ConfigError::ValidationError(_))
            ),
            "{yaml}"
        );
    }
}

#[test]
fn unconstrained_positions_are_checked_independently_of_their_order() {
    let schema = json!({"type": "object"});
    for yaml in [
        "settings: {first: '${env.N}', second: '${env.T}'}",
        "settings: {second: '${env.T}', first: '${env.N}'}",
    ] {
        assert_eq!(
            parse_settings(schema.clone(), yaml),
            json!({"first": 42, "second": true}),
            "{yaml}"
        );
    }
}

fn parse_settings_with(
    schema: Value,
    vars: &[(&str, &str)],
    yaml: &str,
) -> Result<Value, ConfigError> {
    builder::<Settings>(vars)
        .schema(json!({"type": "object", "properties": {"settings": schema}}))
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .map(|config| config.settings)
}

/// Declared types that apply together combine `integer` and `number` into an integer, so an
/// expanded `5` converts just as the literal `5` validates.
#[test]
fn integer_and_number_declared_together_convert_like_the_literal() {
    for schema in [
        json!({"type": "integer", "anyOf": [{"type": "number"}]}),
        json!({"allOf": [{"type": "number"}, {"type": "integer"}]}),
    ] {
        for yaml in ["settings: 5", "settings: ${env.V}"] {
            assert_eq!(
                parse_settings_with(schema.clone(), &[("V", "5")], yaml).unwrap(),
                json!(5),
                "{schema} with {yaml}"
            );
        }
        assert!(matches!(
            parse_settings_with(schema.clone(), &[("V", "1.5")], "settings: ${env.V}"),
            Err(ConfigError::ExpansionError(_))
        ));
    }
}

/// Variant `b` fails on `kind` but leaves `port` unconstrained. The text validates against `b` at
/// `port`, which looks the same as a variant that declares `port` as text, so the variants disagree
/// and the text stays: the literal `42` parses, while the expansion is reported by schema
/// validation. Generated schemas avoid this, because each variant forbids the others' fields.
#[test]
fn a_variant_that_leaves_a_field_unconstrained_keeps_the_text_like_one_that_declares_text() {
    let schema = json!({"oneOf": [
        {"type": "object", "properties": {"kind": {"const": "a"}, "port": {"type": "integer"}}, "required": ["kind"]},
        {"type": "object", "properties": {"kind": {"const": "b"}}, "required": ["kind"]}
    ]});
    assert_eq!(
        parse_settings(schema.clone(), "settings: {kind: a, port: 42}"),
        json!({"kind": "a", "port": 42})
    );
    assert!(matches!(
        parse_settings_with(
            schema,
            &[("N", "42")],
            "settings: {kind: a, port: '${env.N}'}"
        ),
        Err(ConfigError::ValidationError(_))
    ));
}

/// Text YAML reads as null is null wherever the position admits null, just as the literal is.
#[test]
fn empty_text_is_null_where_null_is_admitted() {
    let schema = json!({"type": ["integer", "string", "null"], "anyOf": [{"type": "integer"}, {"type": "null"}]});
    for (vars, yaml) in [
        (&[("V", "")][..], "settings: null"),
        (&[("V", "")][..], "settings: ${env.V}"),
        (&[("V", "~")][..], "settings: ${env.V}"),
        (&[("V", "null")][..], "settings: ${env.V}"),
    ] {
        assert_eq!(
            parse_settings_with(schema.clone(), vars, yaml).unwrap(),
            Value::Null,
            "{vars:?} with {yaml}"
        );
    }
    // A position that does not admit null still reports text that is not a number.
    assert!(matches!(
        parse_settings_with(
            json!({"type": "integer"}),
            &[("V", "")],
            "settings: ${env.V}"
        ),
        Err(ConfigError::ExpansionError(_))
    ));
}

#[test]
fn empty_text_at_an_optional_number_is_none() {
    let parser = builder::<OptionalPort>(&[("EMPTY", ""), ("TILDE", "~")])
        .build()
        .unwrap();
    for yaml in ["port: null", "port: ${env.EMPTY}", "port: ${env.TILDE}"] {
        assert_eq!(parser.parse_yaml(yaml).unwrap().port, None, "{yaml}");
    }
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
    // `schemars` describes these maps with one `patternProperties` entry and
    // `additionalProperties: false`.
    let config: IntegerKeyedConfig = builder(&[("N", "4")])
        .build()
        .unwrap()
        .parse_yaml("counts:\n  '1': ${env.N}\nvalues:\n  '1': ${env.N}")
        .unwrap();
    assert_eq!(config.counts[&1], 4);
    assert_eq!(config.values[&1], json!(4));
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
fn a_name_no_pattern_matches_takes_the_additional_properties_type() {
    let value = parse_value_with_schema(
        "value: { x: '${env.V}', y-a: '${env.V}' }",
        json!({
            "type": "object",
            "properties": { "value": {
                "type": "object",
                "additionalProperties": { "type": "integer" },
                "patternProperties": { "^y-": { "type": "string" } }
            } }
        }),
    );
    assert_eq!(value, json!({ "x": 50, "y-a": "50" }));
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

#[test]
fn a_dynamic_reference_to_text_keeps_the_expanded_text() {
    let scalar = parse_value_with_schema(
        "value: ${env.V}",
        json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": { "value": { "$dynamicRef": "#text" } },
            "$defs": { "Text": { "$dynamicAnchor": "text", "type": "string" } }
        }),
    );
    assert_eq!(scalar, json!("50"));

    let field = parse_value_with_schema(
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
    assert_eq!(field, json!({ "label": "50" }));
}

const DRAFTS: [Draft; 5] = [
    Draft::Draft4,
    Draft::Draft6,
    Draft::Draft7,
    Draft::Draft201909,
    Draft::Draft202012,
];

/// Each reference keyword and the drafts that define it.
const REFERENCE_KEYWORDS: [(&str, &[Draft]); 3] = [
    ("$ref", &DRAFTS),
    ("$recursiveRef", &[Draft::Draft201909]),
    ("$dynamicRef", &[Draft::Draft202012]),
];

/// Every reference keyword under every draft selected through the builder. `Alias` names the root
/// of its resource, `secret`, through the keyword under test. That target is a secret string of at
/// most one character, so `987654` fails it only once typed as text, and the error must not print
/// the value. Where the draft doesn't define the keyword, `Alias` declares nothing and the value
/// takes its plain YAML reading.
///
/// `secret` carries both `id` (draft 4) and `$id` (later drafts) under `definitions`, which every
/// draft searches for ids, so one schema builds under all five.
#[test]
fn each_reference_keyword_types_and_redacts_only_in_the_drafts_that_define_it() {
    for (keyword, defined_in) in REFERENCE_KEYWORDS {
        let schema = json!({
            "id": "https://example.test/root",
            "$id": "https://example.test/root",
            "definitions": {
                "Secret": {
                    "id": "secret",
                    "$id": "secret",
                    "type": "string",
                    "maxLength": 1,
                    "x-apollo-secret": true,
                    "definitions": { "Alias": { keyword: "#" } }
                }
            },
            "properties": { "value": { "$ref": "secret#/definitions/Alias" } }
        });
        for draft in DRAFTS {
            let cell = format!("{keyword} under {draft:?}");
            let parsed = builder::<SchemaConfig>(&[("V", "987654")])
                .draft(draft)
                .schema(schema.clone())
                .build()
                .unwrap()
                .parse_yaml("value: ${env.V}");

            if defined_in.contains(&draft) {
                let report = print_miette(&parsed.expect_err(&cell));
                assert!(
                    report.contains("value failed schema validation (maxLength)"),
                    "{cell}: {report}"
                );
                assert!(!report.contains("987654"), "{cell}: {report}");
            } else {
                assert_eq!(parsed.expect(&cell).value, json!(987654), "{cell}");
            }
        }
    }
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

#[configuration]
struct SecretAndExpandedConfig {
    #[config(required)]
    secret: Redacted<String>,
    #[config(required)]
    port: u16,
}

// Expansion errors are reported before schema validation, so their source and spans must come
// from the redacted copy. A secret elsewhere in the document stays hidden in the message and the
// snippet.
#[test]
fn an_expansion_error_still_redacts_a_secret_elsewhere_in_the_document() {
    let error = builder::<SecretAndExpandedConfig>(&[("PORT", "not-a-number")])
        .build()
        .unwrap()
        .parse_yaml("secret: my-secret-value\nport: ${env.PORT}")
        .expect_err("should fail");
    assert!(
        matches!(error, ConfigError::ExpansionError(_)),
        "expected an expansion error, got {error:?}"
    );

    let report = print_miette(&error);
    assert!(!report.contains("my-secret-value"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}
