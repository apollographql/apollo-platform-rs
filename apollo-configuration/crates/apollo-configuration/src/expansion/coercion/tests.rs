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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    let err = expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["limit"], json!(10));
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    let err = expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["ratio"], json!(1.5));
}

#[test]
fn a_non_boolean_value_at_a_boolean_field_is_a_diagnostic_not_a_string_fallback() {
    let json = json!({ "enabled": "${env.ENABLED}" });
    let schema = json!({
        "type": "object",
        "properties": { "enabled": { "type": "boolean" } },
    });
    // `parse::<bool>` accepts only `true` and `false`, so each of these is an error rather
    // than a value an operator might expect to work.
    for spelling in ["True", "1", "yes"] {
        let vars = MapVariables(HashMap::from([(
            "ENABLED".to_string(),
            spelling.to_string(),
        )]));
        let mut json = json.clone();
        let err = expand(
            &mut json,
            &providers(vars),
            None,
            &schema,
            None,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(
            matches!(err.errors.as_slice(), [ExpandErrorKind::NotABoolean { .. }]),
            "{spelling} should not parse as a boolean"
        );
        assert_eq!(json["enabled"], json!("${env.ENABLED}"));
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
        expand(
            &mut json,
            &providers(vars),
            None,
            &schema,
            None,
            &no_injections(),
        )
        .expect("should succeed");
        assert_eq!(json["limit"], json!(9), "{combinator}");
    }
}

#[test]
fn combinator_alternatives_that_disagree_stay_a_string() {
    for combinator in ["anyOf", "oneOf"] {
        let mut json = json!({ "limit": "${env.LIMIT}" });
        let schema = json!({
            "type": "object",
            "properties": {
                "limit": { combinator: [{ "type": "integer" }, { "type": "boolean" }] },
            },
        });
        let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
        expand(
            &mut json,
            &providers(vars),
            None,
            &schema,
            None,
            &no_injections(),
        )
        .expect("should succeed");
        assert_eq!(json["limit"], json!("9"), "{combinator}");
    }
}

#[test]
fn a_type_array_with_two_disagreeing_kinds_stays_a_string() {
    let mut json = json!({ "limit": "${env.LIMIT}" });
    let schema = json!({
        "type": "object",
        "properties": { "limit": { "type": ["integer", "boolean"] } },
    });
    let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["limit"], json!("9"));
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn all_of_members_that_declare_conflicting_kinds_stay_a_string() {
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["outer"]["inner"]["leaf"], json!(3));
}

#[test]
fn an_all_of_ref_that_resolves_to_no_declared_kind_stays_a_string() {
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["value"], json!("9"));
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn all_of_and_any_of_on_the_same_node_conflict_stays_a_string() {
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["limit"], json!(9));
}

#[test]
fn all_of_preserves_unsupported_and_ambiguous_members() {
    for member in [
        json!({ "type": "string" }),
        json!({ "type": ["integer", "string"] }),
        json!({ "allOf": [{ "type": "integer" }, { "type": "boolean" }] }),
        json!({ "anyOf": [{ "type": "integer" }, {}] }),
        json!({ "oneOf": [{ "type": "integer" }, { "type": "string" }] }),
    ] {
        let mut value = json!({ "limit": "${env.LIMIT}" });
        let schema = json!({
            "properties": { "limit": {
                "allOf": [{ "type": "integer" }, member],
            } },
        });
        let vars = MapVariables(HashMap::from([("LIMIT".into(), "0042".into())]));
        expand(
            &mut value,
            &providers(vars),
            None,
            &schema,
            None,
            &no_injections(),
        )
        .unwrap();
        assert_eq!(value["limit"], json!("0042"), "{schema}");
    }
}

#[test]
fn all_of_checks_both_sibling_disjunctions() {
    for one_of in [
        json!([{ "type": "boolean" }]),
        json!([{ "type": "integer" }, { "type": "string" }]),
    ] {
        let mut value = json!({ "limit": "${env.LIMIT}" });
        let schema = json!({
            "properties": { "limit": {
                "allOf": [{ "type": "integer" }],
                "anyOf": [{ "minimum": 0 }],
                "oneOf": one_of,
            } },
        });
        let vars = MapVariables(HashMap::from([("LIMIT".into(), "0042".into())]));
        expand(
            &mut value,
            &providers(vars),
            None,
            &schema,
            None,
            &no_injections(),
        )
        .unwrap();
        assert_eq!(value["limit"], json!("0042"), "{schema}");
    }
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["outer"]["count"], json!(4));
}

#[test]
fn a_self_referential_schema_terminates() {
    // `outer` runs the loop through the location walk, `direct` through the kind lookup.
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["outer"]["count"], json!("4"));
    assert_eq!(json["direct"], json!("4"));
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    let err = expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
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
    expand(
        &mut json,
        &providers(vars),
        None,
        &schema,
        None,
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["concurrency"], json!(512));
}

fn providers(provider: impl VariableProvider + 'static) -> Vec<Box<dyn VariableProvider>> {
    vec![Box::new(provider)]
}
