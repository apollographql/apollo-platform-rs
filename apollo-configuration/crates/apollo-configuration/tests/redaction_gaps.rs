use apollo_configuration::expansion::MapVariables;
use apollo_configuration::{ConfigParser, configuration};
use serde_json::{Value, json};
mod common;
use common::print_miette;

#[configuration]
struct Config {
    #[allow(dead_code)]
    #[config(skip_validate)]
    value: Value,
}

fn report(schema: Value, yaml: &str) -> String {
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .unwrap_err();
    print_miette(&error)
}

#[test]
fn unevaluated_properties_hide_secret_values() {
    let report = report(
        json!({"type":"object", "properties": {"value": {
            "type":"object", "unevaluatedProperties": {"type":"integer", "x-apollo-secret":true}
        }}}),
        "value: {password: private-literal}",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn unevaluated_items_hide_secret_values() {
    let report = report(
        json!({"type":"object", "properties": {"value": {
            "type":"array", "unevaluatedItems": {"type":"integer", "x-apollo-secret":true}
        }}}),
        "value: [private-literal]",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn unevaluated_items_errors_hide_secret_descendants() {
    let report = report(
        json!({"type":"object", "properties": {"value": {
            "type":"array", "allOf": [{"contains": {"type":"integer"}},
              {"unevaluatedItems": false}],
            "items": {"type":"string", "x-apollo-secret":true}
        }}}),
        "value: [private-literal]",
    );
    assert!(!report.contains("private-literal"), "{report}");
}

#[configuration]
struct Secret {
    value: apollo_redaction::Redacted<String>,
}

#[test]
fn unprefixed_expansions_are_redacted() {
    let error = ConfigParser::<Secret>::builder()
        .add_variables(MapVariables::default())
        .build()
        .unwrap()
        .parse_yaml("value: ${private-literal}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn unevaluated_secrets_are_hidden_when_container_shape_is_wrong() {
    for (schema, yaml) in [
        (
            json!({"type":"array", "unevaluatedItems":{"x-apollo-secret":true}}),
            "value: {password: private-literal}",
        ),
        (
            json!({"type":"object", "unevaluatedProperties":{"x-apollo-secret":true}}),
            "value: [private-literal]",
        ),
    ] {
        let report = report(json!({"properties":{"value":schema}}), yaml);
        assert!(!report.contains("private-literal"), "{report}");
    }
}

#[test]
fn unevaluated_secret_annotations_cover_combined_schemas() {
    let report = report(
        json!({"properties":{"value": {
            "allOf":[{"properties":{"password":{"type":"string"}}}],
            "unevaluatedProperties":{"x-apollo-secret":true},
            "const": {}
        }}}),
        "value: {password: private-literal}",
    );
    assert!(!report.contains("private-literal"), "{report}");
}

#[test]
fn public_unevaluated_values_remain_visible() {
    let report = report(
        json!({"properties":{"value": {
            "type":"array", "unevaluatedItems":{"type":"integer"}
        }}}),
        "value: [public-value]",
    );
    assert!(report.contains("public-value"), "{report}");
}

#[configuration]
struct Programmatic {
    #[config(validate = reject_password)]
    password: apollo_redaction::Redacted<String>,
}

fn reject_password(
    value: &apollo_redaction::Redacted<String>,
    mut errors: apollo_configuration::ErrorCollector<'_>,
) {
    errors.report_simple("password must be at least 16 characters");
    errors.report_simple(format!("invalid password: {}", value));
}

#[test]
fn standalone_validation_preserves_messages_with_redacted_values() {
    let error = apollo_configuration::validate(Programmatic {
        password: "private-programmatic-value".to_string().into(),
    })
    .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-programmatic-value"), "{report}");
    assert!(
        report.contains("password must be at least 16 characters"),
        "{report}"
    );
    assert!(report.contains("invalid password: [REDACTED]"), "{report}");
}
