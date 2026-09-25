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
fn secret_container_aliases_redact_nested_anchor_sources() {
    let report = report(
        json!({"properties":{"value":{"x-apollo-secret":true}}, "required":["missing"]}),
        "scalar: &secret private-literal\ncontainer: &container {password: *secret}\nvalue: *container\n",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn aliased_container_errors_hide_secret_children_but_keep_public_siblings() {
    let report = report(
        json!({"properties":{"value":{
        "properties":{"password":{"x-apollo-secret":true}}, "const":{}
    }},"required":["missing"]}),
        "defaults: &settings {password: private-literal, host: public.example}\nvalue: *settings\n",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("public.example"), "{report}");
}

#[test]
fn aliased_sequences_redact_each_secret_source() {
    let report = report(
        json!({"properties":{"value":{
        "type":"array", "items":{"x-apollo-secret":true}
    }},"required":["missing"]}),
        "defaults: &settings [private-one, private-two]\nvalue: *settings\n",
    );
    for secret in ["private-one", "private-two"] {
        assert!(!report.contains(secret), "{report}");
    }
}

#[test]
fn repeated_unicode_aliases_redact_the_source_once() {
    let report = report(
        json!({"properties":{"value":{
        "type":"array", "items":{"x-apollo-secret":true}
    }},"required":["missing"]}),
        "name: café\ndefaults: &secret sécřet🔑\nvalue: [*secret, *secret]\n",
    );
    assert!(!report.contains("sécřet🔑"), "{report}");
    assert!(report.contains("café"), "{report}");
}

#[test]
fn public_anchors_remain_visible() {
    let report = report(
        json!({"required":["missing"]}),
        "defaults: &settings public-value\nvalue: *settings\n",
    );
    assert!(report.contains("public-value"), "{report}");
}

#[test]
fn multiline_anchor_preserves_later_error_line() {
    let report = report(
        json!({"properties":{"value":{"x-apollo-secret":true},"port":{"type":"integer"}}}),
        "defaults: &password |\n  first-secret-line\n  second-secret-line\nvalue: *password\nport: wrong\n",
    );
    assert!(!report.contains("first-secret-line"));
    assert!(!report.contains("second-secret-line"));
    assert!(report.contains("5:7"), "{report}");
    insta::assert_snapshot!(report);
}

#[test]
fn same_line_redaction_keeps_label_on_public_value() {
    let report = report(
        json!({"properties":{"value":{"x-apollo-secret":true},"port":{"type":"integer"}}}),
        "{defaults: &password sécřet🔑, value: *password, port: wrong}\n",
    );
    assert!(!report.contains("sécřet🔑"));
    insta::assert_snapshot!(report);
}

#[test]
fn aliased_child_error_points_to_its_anchor_definition() {
    let report = report(
        json!({"properties":{"value":{"properties":{"password":{"x-apollo-secret":true},"port":{"type":"integer"}}}}}),
        "defaults: &settings\n  password: private-literal\n  port: wrong\nvalue: *settings\n",
    );
    assert!(!report.contains("private-literal"));
    assert!(report.contains("3:9"), "{report}");
    insta::assert_snapshot!(report);
}

#[test]
fn scalar_alias_error_points_to_the_alias() {
    let report = report(
        json!({"properties":{"value":{"type":"integer","x-apollo-secret":true}}}),
        "defaults: &password private-literal\nvalue: *password\n",
    );
    assert!(!report.contains("private-literal"));
    assert!(report.contains("2:8"), "{report}");
    insta::assert_snapshot!(report);
}

#[test]
fn crlf_anchor_preserves_later_error_line() {
    let report = report(
        json!({"properties":{"value":{"x-apollo-secret":true},"port":{"type":"integer"}}}),
        "defaults: &password |\r\n  first-secret-line\r\n  second-secret-line\r\nvalue: *password\r\nport: wrong\r\n",
    );
    assert!(!report.contains("first-secret-line"));
    assert!(report.contains("5:7"), "{report}");
    insta::assert_snapshot!(report);
}

#[test]
fn expansion_error_after_multiline_anchor_keeps_its_line() {
    use apollo_configuration::expansion::MapVariables;
    let error = ConfigParser::<Config>::builder()
        .schema(json!({"properties":{"value":{"x-apollo-secret":true}}}))
        .add_variables(MapVariables::default())
        .build()
        .unwrap()
        .parse_yaml("defaults: &password |\n  first-secret-line\n  second-secret-line\nvalue: *password\nport: ${env.MISSING}\n")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("first-secret-line"));
    assert!(report.contains("5:7"), "{report}");
    insta::assert_snapshot!(report);
}

#[configuration]
struct Validated {
    defaults: String,
    value: apollo_redaction::Redacted<String>,
    #[config(validate = reject_port)]
    port: u32,
}

fn reject_port(_: &u32, mut errors: apollo_configuration::ErrorCollector<'_>) {
    errors.report_simple("port is unavailable");
}

#[test]
fn custom_validation_after_multiline_anchor_keeps_its_line() {
    let error = ConfigParser::<Validated>::builder()
        .build()
        .unwrap()
        .parse_yaml("defaults: &password |\n  first-secret-line\n  second-secret-line\nvalue: *password\nport: 8080\n")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("first-secret-line"));
    assert!(report.contains("5:7"), "{report}");
    insta::assert_snapshot!(report);
}
