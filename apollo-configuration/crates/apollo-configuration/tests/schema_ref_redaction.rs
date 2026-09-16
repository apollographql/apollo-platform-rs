use apollo_configuration::{Draft, ParseYamlOptions, configuration};
use indoc::indoc;
use serde_json::{Value, json};

mod common;
use common::print_miette;

fn scoped_schema(reference: Option<&str>) -> Value {
    let child = json!({
        "$id": "child/",
        "$defs": {
            "Secret": {"type": "string", "x-apollo-secret": true},
            "Count": {"$id": "count", "type": "integer"}
        },
        "type": "object",
        "properties": {
            "password": {"$ref": "#/$defs/Secret"},
            "port": {"$ref": "count"}
        }
    });
    json!({
        "$id": "https://example.test/config/",
        "$defs": {"Child": child, "Bridge": {"$ref": "child/"}},
        "type": "object",
        "properties": {"value": reference.map_or(child, |target| json!({"$ref": target}))}
    })
}

#[test]
fn diagnostics_redact_references_relative_to_a_nested_id() {
    for reference in [
        None,
        Some("child/"),
        Some("#/$defs/Child"),
        Some("#/$defs/Bridge"),
    ] {
        let error = ParseYamlOptions::default()
            .schema(scoped_schema(reference))
            .parse::<Config>(indoc! {"
                value:
                  password: private-literal
                  port: invalid-port
            "})
            .unwrap_err();
        let report = print_miette(&error);
        assert!(!report.contains("private-literal"), "{report}");
        assert!(report.contains("[REDACTED]"), "{report}");
        assert!(report.contains("invalid-port"), "{report}");
    }
}

#[test]
fn expansion_coerces_references_relative_to_a_nested_id() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    for reference in [
        None,
        Some("child/"),
        Some("#/$defs/Child"),
        Some("#/$defs/Bridge"),
    ] {
        let config = ParseYamlOptions::default()
            .schema(scoped_schema(reference))
            .add_variables(MapVariables(HashMap::from([(
                "PORT".into(),
                "8080".into(),
            )])))
            .parse::<Config>(indoc! {"
                value:
                  password: private-literal
                  port: ${env.PORT}
            "})
            .unwrap();
        assert_eq!(config.value["port"], json!(8080));
    }
}

#[test]
fn scoped_secret_annotations_apply_to_injected_numbers() {
    use apollo_configuration::provenance::Injection;

    let schema = json!({
        "$id": "https://example.test/config/",
        "properties": {
            "value": {
                "$id": "child/",
                "$defs": {"Secret": {"type": "integer", "x-apollo-secret": true, "maximum": 1}},
                "$ref": "#/$defs/Secret"
            }
        }
    });
    let error = ParseYamlOptions::default()
        .schema(schema)
        .inject([Injection::env(&["value"], json!(987654321), "TEST_SECRET")])
        .parse::<Config>("{}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("987654321"), "{report}");
    assert!(report.contains("TEST_SECRET"), "{report}");
}

#[test]
fn a_container_mismatch_redacts_secrets_beneath_scoped_references() {
    let error = ParseYamlOptions::default()
        .schema(scoped_schema(Some("child/")))
        .parse::<Config>(indoc! {"
            value:
              - password: private-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn identical_anchor_names_in_nested_resources_are_not_a_cycle() {
    let schema = json!({
        "properties": {"value": {
            "$id": "https://example.test/outer/",
            "$ref": "#entry",
            "$defs": {"Outer": {
                "$anchor": "entry",
                "allOf": [{
                    "$id": "inner/",
                    "$ref": "#entry",
                    "$defs": {"Inner": {
                        "$anchor": "entry",
                        "type": "object",
                        "properties": {
                            "password": {"type": "string", "x-apollo-secret": true},
                            "port": {"type": "integer"}
                        }
                    }}
                }]
            }}
        }}
    });
    let error = ParseYamlOptions::default()
        .schema(schema)
        .parse::<Config>(indoc! {"
            value:
              password: private-literal
              port: invalid-port
        "})
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    // `port` stays visible only if the inner `#entry` resolved to the inner resource's anchor.
    // Resolving it to the outer one instead leaves the chain unresolved, which redacts everything.
    assert!(report.contains("invalid-port"), "{report}");
}

#[test]
fn a_pointer_resolves_within_its_own_resource() {
    // Both resources define `$defs/Secret`; only the inner one is annotated. A `#/$defs/Secret`
    // inside the child must select the child's.
    let schema = json!({
        "$id": "https://example.test/config/",
        "$defs": {"Secret": {"type": "string"}},
        "type": "object",
        "properties": {"value": {
            "$id": "child/",
            "$defs": {"Secret": {"type": "string", "x-apollo-secret": true}},
            "type": "object",
            "properties": {
                "password": {"$ref": "#/$defs/Secret"},
                "port": {"type": "integer"}
            }
        }}
    });
    let error = ParseYamlOptions::default()
        .schema(schema)
        .parse::<Config>(indoc! {"
            value:
              password: private-literal
              port: invalid-port
        "})
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("invalid-port"), "{report}");
}

#[test]
fn a_nested_resource_resolves_anchors_under_its_own_declared_draft() {
    // The child declares 2020-12, where `$anchor` names a location. Reading the child under the
    // root's draft 7 rules instead, where `$anchor` is not a keyword, leaves `#Secret` unresolved.
    let schema = json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "type": "object",
        "properties": {"value": {
            "$id": "https://example.test/modern/",
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": {"Secret": {
                "$anchor": "Secret",
                "type": "object",
                "properties": {
                    "password": {"type": "string", "x-apollo-secret": true},
                    "port": {"type": "integer"}
                }
            }},
            "$ref": "#Secret"
        }}
    });
    let error = ParseYamlOptions::default()
        .schema(schema)
        .parse::<Config>(indoc! {"
            value:
              password: private-literal
              port: invalid-port
        "})
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("invalid-port"), "{report}");
}

#[test]
fn anchor_resolution_uses_the_selected_or_declared_draft() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    for (draft, uri, id_key) in [
        (
            Draft::Draft4,
            "http://json-schema.org/draft-04/schema#",
            "id",
        ),
        (
            Draft::Draft6,
            "http://json-schema.org/draft-06/schema#",
            "$id",
        ),
        (
            Draft::Draft7,
            "http://json-schema.org/draft-07/schema#",
            "$id",
        ),
        (
            Draft::Draft201909,
            "https://json-schema.org/draft/2019-09/schema",
            "$anchor",
        ),
        (
            Draft::Draft202012,
            "https://json-schema.org/draft/2020-12/schema",
            "$anchor",
        ),
    ] {
        for explicit in [false, true] {
            let anchor = if id_key == "$anchor" {
                "Secret"
            } else {
                "#Secret"
            };
            let mut schema = json!({
                "definitions": {"Secret": {id_key: anchor, "type": "integer", "x-apollo-secret": true}},
                "properties": {"value": {"$ref": "#Secret"}}
            });
            let mut options = ParseYamlOptions::default();
            if explicit {
                options = options.draft(draft);
            } else {
                schema["$schema"] = json!(uri);
            }
            let options = options
                .schema(schema)
                .add_variables(MapVariables(HashMap::from([("VALUE".into(), "42".into())])));
            let config = options.parse::<Config>("value: ${env.VALUE}").unwrap();
            assert_eq!(config.value, json!(42), "{uri}, explicit={explicit}");

            let error = options
                .parse::<Config>("value: private-literal")
                .unwrap_err();
            let report = print_miette(&error);
            assert!(!report.contains("private-literal"), "{uri}: {report}");
            assert!(report.contains("[REDACTED]"), "{uri}: {report}");
        }
    }
}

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
