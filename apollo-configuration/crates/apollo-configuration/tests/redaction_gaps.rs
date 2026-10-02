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

/// Schemas that reach a `token` secret through applicators that depend on sibling values or on
/// the path taken, next to a public integer `port`.
fn conditional_secret_schemas(secret: Value) -> [(&'static str, Value); 4] {
    let port = json!({"type": "integer"});
    [
        (
            "then",
            json!({"properties": {"value": {
                "properties": {"port": port},
                "if": {"required": ["kind"]},
                "then": {"properties": {"token": secret}}
            }}}),
        ),
        (
            "else",
            json!({"properties": {"value": {
                "properties": {"port": port},
                "if": {"required": ["absent"]},
                "else": {"properties": {"token": secret}}
            }}}),
        ),
        (
            "dependentSchemas",
            json!({"properties": {"value": {
                "properties": {"port": port},
                "dependentSchemas": {"kind": {"properties": {"token": secret}}}
            }}}),
        ),
        (
            "$dynamicRef",
            json!({
                "$defs": {"Token": {"$dynamicAnchor": "token", "allOf": [secret]}},
                "properties": {"value": {
                    "properties": {"port": port, "token": {"$dynamicRef": "#token"}}
                }}
            }),
        ),
    ]
}

#[test]
fn conditional_secrets_are_hidden_from_the_snippet_of_a_neighbouring_error() {
    let secret = json!({"type": "string", "x-apollo-secret": true});
    for (keyword, schema) in conditional_secret_schemas(secret) {
        let report = report(
            schema,
            "value: {kind: a, token: private-literal, port: public-port}",
        );
        assert!(!report.contains("private-literal"), "{keyword}: {report}");
        assert!(report.contains("[REDACTED]"), "{keyword}: {report}");
        assert!(report.contains("public-port"), "{keyword}: {report}");
    }
}

#[test]
fn conditional_secrets_that_fail_validation_are_hidden_from_the_message() {
    let secret = json!({"type": "integer", "x-apollo-secret": true});
    for (keyword, schema) in conditional_secret_schemas(secret) {
        let report = report(schema, "value: {kind: a, token: private-literal}");
        assert!(!report.contains("private-literal"), "{keyword}: {report}");
        assert!(report.contains("[REDACTED]"), "{keyword}: {report}");
    }
}

#[test]
fn a_secret_in_an_alternative_that_does_not_match_is_hidden() {
    let report = report(
        json!({"properties": {"value": {"oneOf": [
            {"properties": {"kind": {"const": "direct"},
                            "token": {"type": "string", "x-apollo-secret": true}}},
            {"properties": {"kind": {"const": "pooled"}}}
        ]}}}),
        "value: {kind: unknown, token: private-literal}",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn a_ref_into_an_alternative_redacts_the_secret_and_keeps_its_neighbour() {
    let report = report(
        json!({
            "$defs": {"Creds": {"oneOf": [
                {"properties": {"token": {"type": "string", "x-apollo-secret": true}}},
                {"type": "null"}
            ]}},
            "properties": {
                "value": {"$ref": "#/$defs/Creds/oneOf/0"},
                "port": {"type": "integer"}
            }
        }),
        "value: {token: private-literal}\nport: public-port\n",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("public-port"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn a_secret_under_a_key_that_is_not_a_string_is_hidden() {
    for (schema, yaml) in [
        (
            json!({"properties": {"value": {"additionalProperties": {"x-apollo-secret": true}}}}),
            "value: {1: private-literal}",
        ),
        (
            json!({"properties": {"value": {"properties": {"1": {"x-apollo-secret": true}}}}}),
            "value: {1: private-literal}",
        ),
        (
            json!({"properties": {"value": {"additionalProperties": {"x-apollo-secret": true}}}}),
            "value: {~: private-literal}",
        ),
    ] {
        let report = report(schema, yaml);
        assert!(!report.contains("private-literal"), "{report}");
        assert!(report.contains("[REDACTED]"), "{report}");
    }
}

/// The public decoy and secret targets a relative `target` reaches from the outer base and from
/// `nested/`.
fn nested_scope_targets(kind: &str) -> Value {
    json!({
        "Public": {"$id": "target", "type": kind},
        "Secret": {"$id": "nested/target", "type": kind, "x-apollo-secret": true}
    })
}

/// A reference beneath an unfollowed keyword resolves against the resource scope of every schema
/// between the keyword and the reference. Read from the outer base, `target` would reach the
/// public decoy instead of the secret.
#[test]
fn unfollowed_keyword_preserves_nested_resource_scope() {
    let report = report(
        json!({
            "$id": "https://example.test/",
            "$defs": nested_scope_targets("string"),
            "properties": {"value": {"not": {
                "$id": "nested/",
                "properties": {"token": {"$ref": "target"}}
            }}}
        }),
        "value: {token: private-literal}",
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[configuration]
struct Narrow {
    #[allow(dead_code)]
    #[config(skip_validate)]
    token: u8,
}

/// An injected value has no document span, so whether a message may quote it depends on the
/// schema path alone. The number overflows `u8`, and the deserialization error quotes it unless
/// that path is secret. `contains` passes for a number, so only the path decides.
#[test]
fn an_injected_value_under_a_nested_resource_scope_is_hidden() {
    let schema = json!({
        "$id": "https://example.test/",
        "$defs": nested_scope_targets("integer"),
        "properties": {"token": {"contains": {
            "$id": "nested/",
            "allOf": [{"$ref": "target"}]
        }}}
    });
    let error = ConfigParser::<Narrow>::builder()
        .schema(schema)
        .inject([apollo_configuration::provenance::Injection::env(
            &["token"],
            json!(987654321u64),
            "TOKEN",
        )])
        .build()
        .unwrap()
        .parse_yaml("{}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("987654321"), "{report}");
    assert!(report.contains("TOKEN"), "{report}");
}

/// Redaction under an unfollowed keyword covers the node the keyword applies to. When that node is
/// the document root, the whole document is hidden, public values included.
#[test]
fn an_unfollowed_keyword_at_the_root_hides_the_whole_document() {
    use miette::Diagnostic as _;
    let schema = json!({"not": {"properties": {"token": {"x-apollo-secret": true}}}});
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml("token: private-literal\nport: public-port\n")
        .unwrap_err();
    let source = error.source_code().unwrap();
    let contents = source.read_span(&(0, 0).into(), 0, usize::MAX).unwrap();
    let text = std::str::from_utf8(contents.data()).unwrap();
    assert_eq!(text, "[REDACTED]\n\n");
}

/// Two properties reach the same `tree` schema, one through `extended`, which declares the same
/// dynamic anchor and the secret. A reference to that anchor inside `tree` re-anchors to
/// `extended` only on the path through `extended`. The wrong-shape `children` mapping is hidden
/// whichever property the schema lists first.
#[test]
fn a_secret_reached_by_re_anchoring_is_hidden_whatever_path_reaches_the_schema_first() {
    for reference in [json!({"$dynamicRef": "#node"}), json!({"$ref": "#node"})] {
        for (extended, plain) in [("value", "plain"), ("a_value", "z_plain")] {
            let schema = json!({
                "properties": {extended: {"$ref": "extended"}, plain: {"$ref": "tree"}},
                "$defs": {
                    "tree": {
                        "$id": "tree",
                        "$dynamicAnchor": "node",
                        "properties": {"children": {"type": "array", "items": reference}}
                    },
                    "extended": {
                        "$id": "extended",
                        "$dynamicAnchor": "node",
                        "$ref": "tree",
                        "properties": {"token": {"x-apollo-secret": true}}
                    }
                }
            });
            let report = report(
                schema,
                &format!("{extended}:\n  children:\n    token: private-literal\n"),
            );
            assert!(
                !report.contains("private-literal"),
                "{reference} {extended}: {report}"
            );
        }
    }
}
