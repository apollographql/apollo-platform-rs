use apollo_configuration::{ParseYamlOptions, configuration};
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
    let error = ParseYamlOptions::default()
        .schema(schema)
        .parse::<Config>(yaml)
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
