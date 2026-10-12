use crate::errors::ExpandErrorKind;
use crate::expansion::tests::expand;
use crate::expansion::{MapVariables, VariableProvider};
use crate::provenance::ProvenanceMap;
use serde_json::json;
use std::collections::HashMap;

fn no_injections() -> ProvenanceMap {
    ProvenanceMap::default()
}

#[test]
fn coerces_numeric_field_declared_by_the_schema() {
    let mut json = json!({ "concurrency": "${env.MAX_CONCURRENCY}" });
    let schema = json!({
        "type": "object",
        "properties": { "concurrency": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([(
        "MAX_CONCURRENCY".to_string(),
        "512".to_string(),
    )]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["concurrency"], json!(512));
}

#[test]
fn coerces_boolean_field_declared_by_the_schema() {
    let mut json = json!({ "enabled": "${env.ENABLED}" });
    let schema = json!({
        "type": "object",
        "properties": { "enabled": { "type": "boolean" } },
    });
    let vars = MapVariables(HashMap::from([("ENABLED".to_string(), "true".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["enabled"], json!(true));
}

#[test]
fn non_numeric_value_at_a_numeric_field_is_a_diagnostic_not_a_string_fallback() {
    let mut json = json!({ "concurrency": "${env.MAX_CONCURRENCY}" });
    let schema = json!({
        "type": "object",
        "properties": { "concurrency": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([(
        "MAX_CONCURRENCY".to_string(),
        "not-a-number".to_string(),
    )]));
    let err = expand(&mut json, &providers(vars), None, &schema, &no_injections())
        .expect_err("should fail");
    assert!(matches!(
        err.errors.as_slice(),
        [ExpandErrorKind::NotANumber { .. }]
    ));
    // The failed coercion must not have silently left the field as a plain string either.
    assert_eq!(json["concurrency"], json!("${env.MAX_CONCURRENCY}"));
}

#[test]
fn partial_expansion_stays_a_string_even_for_a_numeric_field() {
    let mut json = json!({ "concurrency": "count-${env.MAX_CONCURRENCY}" });
    let schema = json!({
        "type": "object",
        "properties": { "concurrency": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([(
        "MAX_CONCURRENCY".to_string(),
        "512".to_string(),
    )]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["concurrency"], json!("count-512"));
}

#[test]
fn plain_string_field_is_never_coerced() {
    let mut json = json!({ "name": "${env.NAME}" });
    let schema = json!({
        "type": "object",
        "properties": { "name": { "type": "string" } },
    });
    let vars = MapVariables(HashMap::from([("NAME".to_string(), "512".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["name"], json!("512"));
}

#[test]
fn optional_numeric_field_still_coerces() {
    // `Option<usize>` renders as `"type": ["integer", "null"]`; the `null` alternative must
    // not stop the field from being seen as numeric.
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": { "limit": { "type": ["integer", "null"] } },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "10".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!(10));
}

#[test]
fn an_optional_numeric_field_that_does_not_parse_is_a_diagnostic() {
    for limit in [
        json!({ "type": ["integer", "null"] }),
        json!({ "anyOf": [{ "type": "integer" }, { "type": "null" }] }),
    ] {
        let schema = json!({ "type": "object", "properties": { "limit": limit } });
        let mut json = json!({ "limit": "${env.LIMIT}" });
        let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "abc".to_string())]));
        let err = expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect_err("should fail");
        assert!(
            matches!(err.errors.as_slice(), [ExpandErrorKind::NotANumber { .. }]),
            "{schema}"
        );
    }
}

#[test]
fn ref_to_a_numeric_definition_still_coerces() {
    let mut json = json!({ "count": "${env.COUNT}" });
    let schema = json!({
        "type": "object",
        "properties": { "count": { "$ref": "#/$defs/Count" } },
        "$defs": { "Count": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([("COUNT".to_string(), "7".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["count"], json!(7));
}

#[test]
fn a_non_integral_value_at_an_integer_field_is_a_diagnostic() {
    let mut json = json!({ "port": "${env.PORT}" });
    let schema = json!({
        "type": "object",
        "properties": { "port": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([("PORT".to_string(), "1.5".to_string())]));
    let err = expand(&mut json, &providers(vars), None, &schema, &no_injections())
        .expect_err("should fail");
    assert!(matches!(
        err.errors.as_slice(),
        [ExpandErrorKind::NotANumber { .. }]
    ));
    assert_eq!(json["port"], json!("${env.PORT}"));
}

#[test]
fn a_non_integral_value_at_a_number_field_coerces_to_a_float() {
    let mut json = json!({ "ratio": "${env.RATIO}" });
    let schema = json!({
        "type": "object",
        "properties": { "ratio": { "type": "number" } },
    });
    let vars = MapVariables(HashMap::from([("RATIO".to_string(), "1.5".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["ratio"], json!(1.5));
}

#[test]
fn a_non_boolean_value_at_a_boolean_field_is_a_diagnostic_not_a_string_fallback() {
    let json = json!({ "enabled": "${env.ENABLED}" });
    let schema = json!({
        "type": "object",
        "properties": { "enabled": { "type": "boolean" } },
    });
    // YAML reads none of these as a boolean, so each is an error rather than a value an operator
    // might expect to work.
    for spelling in ["1", "yes", "on"] {
        let vars = MapVariables(HashMap::from([(
            "ENABLED".to_string(),
            spelling.to_string(),
        )]));
        let mut json = json.clone();
        let err = expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect_err("should fail");
        assert!(
            matches!(err.errors.as_slice(), [ExpandErrorKind::NotABoolean { .. }]),
            "{spelling} should not parse as a boolean"
        );
        assert_eq!(json["enabled"], json!("${env.ENABLED}"));
    }
}

#[test]
fn every_yaml_boolean_spelling_coerces_at_a_boolean_field() {
    let schema = json!({
        "type": "object",
        "properties": { "enabled": { "type": "boolean" } },
    });
    for (spelling, expected) in [
        ("true", true),
        ("True", true),
        ("TRUE", true),
        ("false", false),
        ("False", false),
        ("FALSE", false),
    ] {
        let mut json = json!({ "enabled": "${env.ENABLED}" });
        let vars = MapVariables(HashMap::from([(
            "ENABLED".to_string(),
            spelling.to_string(),
        )]));
        expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect("should succeed");
        assert_eq!(json["enabled"], json!(expected), "{spelling}");
    }
}

#[test]
fn map_value_field_coerces_through_additional_properties() {
    let mut json = json!({ "overrides": { "some_key": "${env.OVERRIDE}" } });
    let schema = json!({
        "type": "object",
        "properties": {
            "overrides": {
                "type": "object",
                "additionalProperties": { "type": "integer" },
            },
        },
    });
    let vars = MapVariables(HashMap::from([("OVERRIDE".to_string(), "3".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["overrides"]["some_key"], json!(3));
}

#[test]
fn an_all_digit_map_key_still_coerces() {
    let mut json = json!({ "overrides": { "1": "${env.OVERRIDE}" } });
    let schema = json!({
        "type": "object",
        "properties": {
            "overrides": {
                "type": "object",
                "additionalProperties": { "type": "integer" },
            },
        },
    });
    let vars = MapVariables(HashMap::from([("OVERRIDE".to_string(), "3".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["overrides"]["1"], json!(3));
}

#[test]
fn combinator_alternatives_that_agree_on_a_kind_coerce() {
    for combinator in ["anyOf", "oneOf"] {
        let mut json = json!({ "limit": "${env.LIMIT}" });
        let schema = json!({
            "type": "object",
            "properties": {
                "limit": { combinator: [{ "type": "integer", "maximum": 0 }, { "type": "integer", "minimum": 1 }] },
            },
        });
        let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
        expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect("should succeed");
        assert_eq!(json["limit"], json!(9), "{combinator}");
    }
}

#[test]
fn alternatives_of_different_kinds_keep_the_text() {
    // The alternatives disagree on the type, so the text stays.
    for limit in [
        json!({ "anyOf": [{ "type": "integer" }, { "type": "boolean" }] }),
        json!({ "oneOf": [{ "type": "integer" }, { "type": "boolean" }] }),
        json!({ "type": ["integer", "boolean"] }),
    ] {
        let schema = json!({ "type": "object", "properties": { "limit": limit } });
        for text in ["9", "true"] {
            let mut json = json!({ "limit": "${env.LIMIT}" });
            let vars = MapVariables(HashMap::from([("LIMIT".to_string(), text.to_string())]));
            expand(&mut json, &providers(vars), None, &schema, &no_injections())
                .expect("should succeed");
            assert_eq!(json["limit"], json!(text), "{schema}");
        }
    }
}

#[test]
fn a_union_with_a_string_alternative_keeps_the_text() {
    for (limit, text, expected) in [
        (
            json!({ "oneOf": [{ "type": "integer", "maximum": 5 }, { "type": "string" }] }),
            "42",
            json!("42"),
        ),
        // Text and a number are both declared, so the alternatives disagree and the text stays.
        (json!({ "type": ["integer", "string"] }), "42", json!("42")),
        (
            json!({ "type": ["integer", "string"] }),
            "0042",
            json!("0042"),
        ),
        // An alternative that accepts anything leaves the position unconstrained: YAML reading.
        (
            json!({ "anyOf": [{ "type": "integer" }, {}] }),
            "0042",
            json!("0042"),
        ),
        (
            json!({ "anyOf": [{ "type": "integer" }, {}] }),
            "42",
            json!(42),
        ),
    ] {
        let schema = json!({ "type": "object", "properties": { "limit": limit } });
        let mut json = json!({ "limit": "${env.LIMIT}" });
        let vars = MapVariables(HashMap::from([("LIMIT".to_string(), text.to_string())]));
        expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect("should succeed");
        assert_eq!(json["limit"], expected, "{schema} with {text}");
    }
}

#[test]
fn a_field_wrapped_in_a_single_member_all_of_ref_still_coerces() {
    let mut json = json!({ "supergraph": { "introspection": "${env.INTROSPECTION}" } });
    let schema = json!({
        "type": "object",
        "properties": {
            "supergraph": {
                "description": "Supergraph-related configuration.",
                "default": {},
                "allOf": [{ "$ref": "#/$defs/Supergraph" }],
            },
        },
        "$defs": {
            "Supergraph": {
                "type": "object",
                "properties": { "introspection": { "type": "boolean" } },
            },
        },
    });
    let vars = MapVariables(HashMap::from([(
        "INTROSPECTION".to_string(),
        "true".to_string(),
    )]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["supergraph"]["introspection"], json!(true));
}

#[test]
fn an_all_of_member_that_only_declares_a_description_is_ignored() {
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "limit": {
                "allOf": [
                    { "description": "An upper bound." },
                    { "type": "integer" },
                ],
            },
        },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn all_of_members_that_declare_conflicting_kinds_keep_the_text() {
    // No value satisfies both members; the declared types conflict, so the text stays for schema
    // validation to reject.
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "limit": {
                "allOf": [
                    { "type": "integer" },
                    { "type": "boolean" },
                ],
            },
        },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!("9"));
}

#[test]
fn all_of_wrapped_refs_nest_two_levels_deep() {
    let mut json = json!({ "outer": { "inner": { "leaf": "${env.LEAF}" } } });
    let schema = json!({
        "type": "object",
        "properties": {
            "outer": {
                "description": "Outer.",
                "allOf": [{ "$ref": "#/$defs/Outer" }],
            },
        },
        "$defs": {
            "Outer": {
                "type": "object",
                "properties": {
                    "inner": {
                        "description": "Inner.",
                        "allOf": [{ "$ref": "#/$defs/Inner" }],
                    },
                },
            },
            "Inner": {
                "type": "object",
                "properties": { "leaf": { "type": "integer" } },
            },
        },
    });
    let vars = MapVariables(HashMap::from([("LEAF".to_string(), "3".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["outer"]["inner"]["leaf"], json!(3));
}

#[test]
fn an_all_of_ref_that_declares_no_type_resolves_like_yaml() {
    let mut json = json!({ "value": "${env.VALUE}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "value": {
                "description": "Undeclared.",
                "allOf": [{ "$ref": "#/$defs/Undeclared" }],
            },
        },
        "$defs": { "Undeclared": {} },
    });
    let vars = MapVariables(HashMap::from([("VALUE".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["value"], json!(9));
}

#[test]
fn all_of_and_any_of_on_the_same_node_combine_by_agreement() {
    // Numeric bounds constrain values without declaring their type.
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "limit": {
                "allOf": [{ "$ref": "#/$defs/Limit" }],
                "anyOf": [{ "maximum": 0 }, { "minimum": 1 }],
            },
        },
        "$defs": { "Limit": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn all_of_and_any_of_on_the_same_node_conflict_keeps_the_text() {
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "limit": {
                "allOf": [{ "$ref": "#/$defs/Limit" }],
                "anyOf": [{ "type": "boolean" }, { "type": "boolean" }],
            },
        },
        "$defs": { "Limit": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!("9"));
}

#[test]
fn an_all_of_member_that_excludes_the_value_excludes_the_whole_alternative() {
    // Expansion produces a non-null value, excluding the null-only alternative.
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": {
            "limit": {
                "anyOf": [
                    { "allOf": [{ "type": "null" }] },
                    { "type": "integer" },
                ],
            },
        },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn a_field_below_a_combinator_still_coerces() {
    // The shape `Option<Struct>` and a `#[configuration]` enum's mode-selection variants
    // both produce: the node at `outer` declares no `properties` of its own.
    let mut json = json!({ "outer": { "count": "${env.COUNT}" } });
    let schema = json!({
        "type": "object",
        "properties": {
            "outer": {
                "anyOf": [{ "$ref": "#/$defs/Inner" }, { "type": "null" }],
            },
        },
        "$defs": {
            "Inner": {
                "type": "object",
                "properties": { "count": { "type": "integer" } },
            },
        },
    });
    let vars = MapVariables(HashMap::from([("COUNT".to_string(), "4".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["outer"]["count"], json!(4));
}

#[test]
fn a_self_referential_schema_terminates_and_resolves_like_yaml() {
    let mut json = json!({
        "outer": { "count": "${env.COUNT}" },
        "direct": "${env.COUNT}",
    });
    let schema = json!({
        "type": "object",
        "properties": {
            "outer": { "$ref": "#/$defs/Loop" },
            "direct": { "$ref": "#/$defs/Loop" },
        },
        "$defs": {
            "Loop": { "anyOf": [
                { "$ref": "#/$defs/Loop" },
                { "$ref": "#/$defs/Loop" },
                { "$ref": "#/$defs/Loop" }
            ] },
        },
    });
    let vars = MapVariables(HashMap::from([("COUNT".to_string(), "4".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["outer"]["count"], json!(4));
    assert_eq!(json["direct"], json!(4));
}

/// A chain of `$ref` hops terminates in an integer; it is long, but nothing about it is
/// ambiguous, so the declared type must still reach the value.
#[test]
fn a_long_acyclic_ref_chain_still_coerces() {
    const HOPS: usize = 64;

    let mut defs = serde_json::Map::new();
    for hop in 0..HOPS {
        defs.insert(
            format!("Hop{hop}"),
            json!({ "$ref": format!("#/$defs/Hop{}", hop + 1) }),
        );
    }
    defs.insert(format!("Hop{HOPS}"), json!({ "type": "integer" }));

    let mut json = json!({ "port": "${env.PORT}" });
    let schema = json!({
        "type": "object",
        "properties": { "port": { "$ref": "#/$defs/Hop0" } },
        "$defs": defs,
    });
    let vars = MapVariables(HashMap::from([("PORT".to_string(), "8080".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["port"], json!(8080));
}

#[test]
fn a_default_containing_a_dollar_is_still_a_whole_expansion() {
    let mut json = json!({ "limit": "${env.LIMIT:-$$1}" });
    let schema = json!({
        "type": "object",
        "properties": { "limit": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::new());
    let err = expand(&mut json, &providers(vars), None, &schema, &no_injections())
        .expect_err("should fail");
    // Dollar signs inside a fallback do not make the reference a partial expansion.
    assert!(matches!(
        err.errors.as_slice(),
        [ExpandErrorKind::NotANumber { .. }]
    ));
}

#[test]
fn a_trailing_brace_after_the_reference_is_not_a_whole_expansion() {
    let mut json = json!({ "limit": "${env.LIMIT}}" });
    let schema = json!({
        "type": "object",
        "properties": { "limit": { "type": "integer" } },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["limit"], json!("9}"));
}

#[test]
fn coerces_a_field_whose_type_is_reached_through_a_named_anchor() {
    let mut json = json!({ "concurrency": "${env.MAX_CONCURRENCY}" });
    let schema = json!({
        "$defs": { "Concurrency": { "$anchor": "Concurrency", "type": "integer" } },
        "type": "object",
        "properties": { "concurrency": { "$ref": "#Concurrency" } },
    });
    let vars = MapVariables(HashMap::from([(
        "MAX_CONCURRENCY".to_string(),
        "512".to_string(),
    )]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["concurrency"], json!(512));
}

#[test]
fn dynamic_references_reach_the_declared_type_in_nested_resources() {
    // Each value reads differently as plain YAML: `0042` would stay text and `true` would become
    // a boolean, so only the type behind each reference produces these results.
    let mut value = json!({
        "integer": "${env.INTEGER}",
        "number": "${env.NUMBER}",
        "string": "${env.STRING}",
    });
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$id": "https://example.test/config/",
        "$defs": {
            "Integer": {
                "$id": "int",
                "$dynamicAnchor": "value",
                "type": "integer"
            },
            "Number": {
                "$id": "num",
                "$dynamicAnchor": "value",
                "type": "number"
            },
            "String": {
                "$id": "str",
                "$dynamicAnchor": "value",
                "type": "string"
            }
        },
        "type": "object",
        "properties": {
            "integer": {"$dynamicRef": "int#value"},
            "number": {"$dynamicRef": "num#value"},
            "string": {"$dynamicRef": "str#value"}
        }
    });
    let vars = MapVariables(HashMap::from([
        ("INTEGER".into(), "0042".into()),
        ("NUMBER".into(), "0042".into()),
        ("STRING".into(), "true".into()),
    ]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(
        value,
        json!({"integer": 42, "number": 42, "string": "true"})
    );
}

#[test]
fn recursive_reference_coerces_a_scalar_in_its_resource_root() {
    let mut value = json!({"count": "${env.COUNT}"});
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2019-09/schema",
        "$id": "https://example.test/config/",
        "$defs": {
            "Count": {
                "$id": "count",
                "$recursiveAnchor": true,
                "type": "integer",
                "$defs": {"Alias": {"$recursiveRef": "#"}}
            }
        },
        "properties": {"count": {"$ref": "count#/$defs/Alias"}}
    });
    // As plain YAML, `0042` would stay text.
    let vars = MapVariables(HashMap::from([("COUNT".into(), "0042".into())]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(value["count"], json!(42));
}

/// Each reference's static target keeps the text, so only the outer schema the dynamic scope
/// selects can give the value its type. `0042` and `true` both stay text unless it does.
#[test]
fn dynamic_and_recursive_references_take_the_type_the_dynamic_scope_selects() {
    for (kind, text, expected) in [
        ("integer", "0042", json!(42)),
        ("number", "0042", json!(42)),
        ("boolean", "true", json!(true)),
    ] {
        // A generic list: its own `item` default is a string, overridden by the root's `item`.
        let dynamic = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$id": "https://example.test/root",
            "$ref": "list",
            "$defs": {
                "Item": {"$dynamicAnchor": "item", "type": kind},
                "List": {
                    "$id": "list",
                    "$defs": {"Default": {"$dynamicAnchor": "item", "type": "string"}},
                    "type": "object",
                    "properties": {"value": {"$dynamicRef": "#item"}}
                }
            }
        });
        // `tree` alone allows text or the kind, which keeps the text; the root it extends, which
        // `$recursiveRef` selects for `child`, narrows `count` to the kind.
        let recursive = json!({
            "$schema": "https://json-schema.org/draft/2019-09/schema",
            "$id": "https://example.test/root",
            "$recursiveAnchor": true,
            "$ref": "tree",
            "properties": {"count": {"type": kind}},
            "$defs": {
                "Tree": {
                    "$id": "tree",
                    "$recursiveAnchor": true,
                    "type": "object",
                    "properties": {
                        "child": {"$recursiveRef": "#"},
                        "count": {"type": [kind, "string"]}
                    }
                }
            }
        });

        for (schema, mut value, pointer) in [
            (dynamic, json!({"value": "${env.V}"}), "/value"),
            (recursive, json!({"child": {"count": "${env.V}"}}), "/child/count"),
        ] {
            let vars = MapVariables(HashMap::from([("V".into(), text.into())]));
            expand(
                &mut value,
                &providers(vars),
                None,
                &schema,
                &no_injections(),
            )
            .unwrap();
            assert_eq!(value.pointer(pointer), Some(&expected), "{kind}: {schema}");
        }
    }
}

#[test]
fn dynamic_reference_declares_no_type_when_the_effective_draft_does_not_support_it() {
    // `$dynamicRef` is not a draft 7 keyword, so a draft 7 schema that uses it declares nothing
    // at that position: the text takes its plain YAML reading rather than the string type the
    // reference would reach under draft 2020-12.
    let mut value = json!({"count": "${env.COUNT}"});
    let schema = json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$defs": {
            "Count": {"$dynamicAnchor": "count", "type": "string"}
        },
        "properties": {"count": {"$dynamicRef": "#count"}}
    });
    let vars = MapVariables(HashMap::from([("COUNT".into(), "42".into())]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(value["count"], json!(42));
}

#[test]
fn conflicting_reference_constraints_leave_the_expansion_as_a_string() {
    let mut value = json!({"value": "${env.VALUE}"});
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": {
            "Integer": {"$anchor": "integer", "type": "integer"},
            "Boolean": {"$dynamicAnchor": "boolean", "type": "boolean"}
        },
        "properties": {"value": {
            "$ref": "#integer",
            "$dynamicRef": "#boolean"
        }}
    });
    let vars = MapVariables(HashMap::from([("VALUE".into(), "1".into())]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(value["value"], json!("1"));
}

#[test]
fn an_unresolvable_dynamic_reference_is_an_invalid_schema() {
    // A `$dynamicRef` with no matching dynamic anchor anywhere in scope cannot resolve, so the
    // schema itself is invalid -- the same way an unresolvable `$ref` is -- rather than silently
    // leaving the position unconstrained.
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "properties": {"value": {"$dynamicRef": "#missing"}}
    });

    jsonschema::validator_for(&schema).expect_err("an unresolvable $dynamicRef is invalid");
}

#[test]
fn a_cyclic_dynamic_reference_that_declares_no_type_coerces_like_yaml() {
    // The reference only ever re-enters its own cycle, so no node anywhere on it declares a
    // type: the position is unconstrained, the same as any other position nothing declares.
    let mut value = json!({"value": "${env.VALUE}"});
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$defs": {"Loop": {
            "$dynamicAnchor": "loop",
            "$dynamicRef": "#loop"
        }},
        "properties": {"value": {"$dynamicRef": "#loop"}}
    });
    let vars = MapVariables(HashMap::from([("VALUE".into(), "42".into())]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(value["value"], json!(42));
}

#[test]
fn recursive_document_paths_are_not_reference_cycles() {
    let schemas = [
        (
            "$ref",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "type": "object",
                "properties": {
                    "count": {"type": "integer"},
                    "child": {"$ref": "#"}
                }
            }),
        ),
        (
            "$dynamicRef",
            json!({
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$dynamicAnchor": "node",
                "type": "object",
                "properties": {
                    "count": {"type": "integer"},
                    "child": {"$dynamicRef": "#node"}
                }
            }),
        ),
        (
            "$recursiveRef",
            json!({
                "$schema": "https://json-schema.org/draft/2019-09/schema",
                "$recursiveAnchor": true,
                "type": "object",
                "properties": {
                    "count": {"type": "integer"},
                    "child": {"$recursiveRef": "#"}
                }
            }),
        ),
    ];

    for (keyword, schema) in schemas {
        let mut value = json!({
            "child": {"child": {"child": {"child": {
                "count": "${env.COUNT}"
            }}}}
        });
        // As plain YAML, `0042` would stay text, so 42 shows the reference reached `count`.
        let vars = MapVariables(HashMap::from([("COUNT".into(), "0042".into())]));

        expand(
            &mut value,
            &providers(vars),
            None,
            &schema,
            &no_injections(),
        )
        .unwrap();

        assert_eq!(
            value["child"]["child"]["child"]["child"]["count"],
            json!(42),
            "{keyword}"
        );
    }
}

#[test]
fn draft7_ignores_a_null_type_beside_ref() {
    let mut value = json!({"count": "${env.COUNT}"});
    let schema = json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "definitions": {"Count": {"type": "integer"}},
        "properties": {"count": {
            "$ref": "#/definitions/Count",
            "type": "null"
        }}
    });
    let vars = MapVariables(HashMap::from([("COUNT".into(), "42".into())]));

    expand(
        &mut value,
        &providers(vars),
        None,
        &schema,
        &no_injections(),
    )
    .unwrap();

    assert_eq!(value["count"], json!(42));
}

fn providers(provider: impl VariableProvider + 'static) -> Vec<Box<dyn VariableProvider>> {
    vec![Box::new(provider)]
}

#[test]
fn direct_and_mutual_reference_cycles_resolve_like_yaml() {
    for definitions in [
        json!({"A": {"$ref": "#/$defs/A"}}),
        json!({"A": {"$ref": "#/$defs/B"}, "B": {"$ref": "#/$defs/A"}}),
    ] {
        let schema = json!({
            "$defs": definitions,
            "properties": {"count": {"$ref": "#/$defs/A"}}
        });
        let mut value = json!({"count": "${env.COUNT}"});
        let vars = MapVariables(HashMap::from([("COUNT".into(), "4".into())]));
        expand(
            &mut value,
            &providers(vars),
            None,
            &schema,
            &no_injections(),
        )
        .unwrap();
        assert_eq!(value["count"], json!(4));
    }
}

#[test]
fn a_declared_integer_converts_where_it_must_also_be_one_of_listed_numbers() {
    let schema = json!({
        "type": "object",
        "properties": { "level": { "type": "integer", "enum": [1, 2] } },
    });
    let mut json = json!({ "level": "${env.LEVEL}" });
    let vars = MapVariables(HashMap::from([("LEVEL".to_string(), "1".to_string())]));
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
    assert_eq!(json["level"], json!(1));
}
