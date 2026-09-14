use apollo_configuration::{Draft, ParseYamlOptions, configuration};
use indoc::indoc;
use serde_json::{Value, json};

mod common;
use common::print_miette;

#[configuration]
struct Config {
    #[allow(dead_code)]
    #[config(skip_validate)]
    value: Value,
}

#[test]
fn diagnostics_redact_through_reference_chains_and_escaped_pointer_segments() {
    for target in [
        "#/definitions/Secret",
        "#/$defs/Secret",
        "#/definitions/Secret~1~0",
    ] {
        let secret = json!({
            "type": "object",
            "properties": {
                "password": {"type": "string", "x-apollo-secret": true},
                "port": {"type": "integer"}
            }
        });
        let schema = json!({
            "definitions": {
                "Bridge": {"$ref": target},
                "Secret": secret.clone(),
                // Reached as `Secret~1~0`: a pointer escapes `/` and `~` in a segment.
                "Secret/~": secret
            },
            "$defs": {"Secret": secret.clone()},
            "type": "object",
            "properties": {"value": {"$ref": "#/definitions/Bridge"}}
        });
        let options = ParseYamlOptions::default()
            .draft(Draft::Draft7)
            .schema(schema);

        let error = options
            .parse::<Config>(indoc! {"
                value:
                  password: private-literal
                  port: invalid-port
            "})
            .unwrap_err();
        let report = print_miette(&error);

        assert!(!report.contains("private-literal"), "{target}: {report}");
        assert!(report.contains("[REDACTED]"), "{target}: {report}");
        assert!(report.contains("invalid-port"), "{target}: {report}");
    }
}

#[test]
fn missing_reference_returns_an_invalid_schema_diagnostic() {
    let options = ParseYamlOptions::default().schema(json!({
        "properties": {"value": {"$ref": "#/definitions/Missing"}}
    }));

    let error = options.parse::<Config>("value: example").unwrap_err();
    let report = print_miette(&error);

    assert!(
        report.contains("apollo::configuration::invalid_schema"),
        "{report}"
    );
    assert!(!report.contains("example"), "{report}");
}

#[test]
fn an_explicitly_selected_draft_resolves_that_draft_s_own_anchors() {
    // Draft 7 makes a subschema addressable with a fragment-only `$id`, which 2020-12 does not
    // read as an anchor. The schema declares no `$schema`, so only the caller's `.draft()`
    // selection says which set of rules applies.
    let schema = json!({
        "definitions": {
            "Secret": {
                "$id": "#Secret",
                "type": "object",
                "properties": {
                    "password": {"type": "string", "x-apollo-secret": true},
                    "port": {"type": "integer"}
                }
            }
        },
        "type": "object",
        "properties": {"value": {"$ref": "#Secret"}}
    });
    let options = ParseYamlOptions::default()
        .draft(Draft::Draft7)
        .schema(schema);

    let error = options
        .parse::<Config>(indoc! {"
            value:
              password: private-literal
              port: invalid-port
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}
