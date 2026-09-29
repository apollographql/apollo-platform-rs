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
    // `parse::<bool>` accepts only `true` and `false`, so each of these is an error rather
    // than a value an operator might expect to work.
    for spelling in ["True", "1", "yes"] {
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
fn combinator_alternatives_of_different_scalar_kinds_resolve_like_yaml() {
    for combinator in ["anyOf", "oneOf"] {
        let mut json = json!({ "limit": "${env.LIMIT}" });
        let schema = json!({
            "type": "object",
            "properties": {
                "limit": { combinator: [{ "type": "integer" }, { "type": "boolean" }] },
            },
        });
        let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
        expand(&mut json, &providers(vars), None, &schema, &no_injections())
            .expect("should succeed");
        assert_eq!(json["limit"], json!(9), "{combinator}");
    }
}

#[test]
fn a_type_array_of_scalar_kinds_resolves_like_yaml() {
    let schema = json!({ "type": ["string", "integer", "boolean", "null"] });
    assert_eq!(expand_value(schema.clone(), "9"), json!(9));
    assert_eq!(expand_value(schema.clone(), "false"), json!(false));
    assert_eq!(expand_value(schema.clone(), "~"), json!(null));
    assert_eq!(expand_value(schema, "nine"), json!("nine"));
}

#[test]
fn a_scalar_union_keeps_the_text_when_yaml_reads_a_type_it_does_not_allow() {
    for schema in [
        json!({ "type": ["string", "integer"] }),
        json!({ "anyOf": [{ "type": "string" }, { "type": "integer" }] }),
    ] {
        for text in ["true", "", "~", "1.5"] {
            assert_eq!(
                expand_value(schema.clone(), text),
                json!(text),
                "{schema} {text:?}"
            );
        }
        assert_eq!(expand_value(schema.clone(), "42"), json!(42), "{schema}");
    }
    // `number` admits integers as well as floats.
    let schema = json!({ "type": ["string", "number"] });
    assert_eq!(expand_value(schema.clone(), "42"), json!(42));
    assert_eq!(expand_value(schema, "1.5"), json!(1.5));
}

#[test]
fn a_position_without_a_declared_type_resolves_like_the_same_yaml_literal() {
    // `serde_json::Value` fields and free-form map values declare no type.
    let unconstrained = json!({});
    for (text, expected) in [
        ("", json!(null)),
        ("~", json!(null)),
        ("null", json!(null)),
        ("NULL", json!(null)),
        ("true", json!(true)),
        ("False", json!(false)),
        ("5", json!(5)),
        ("-5", json!(-5)),
        ("+5", json!(5)),
        ("0x1F", json!(31)),
        ("0o17", json!(15)),
        ("0b11", json!(3)),
        ("1.5", json!(1.5)),
        ("1e3", json!(1000.0)),
        ("-.5", json!(-0.5)),
        // YAML 1.2 reads each of these as a string.
        ("0042", json!("0042")),
        ("yes", json!("yes")),
        ("1_000", json!("1_000")),
        ("Infinity", json!("Infinity")),
        ("18446744073709551615", json!(u64::MAX)),
    ] {
        assert_eq!(
            expand_value(unconstrained.clone(), text),
            expected,
            "{text:?}"
        );
    }
}

#[test]
fn text_that_is_not_a_single_yaml_scalar_stays_a_string() {
    // Written literally, each of these would be YAML syntax, such as a comment, quotes or a
    // collection, rather than a value.
    for text in [
        "5 # a comment",
        "#fff",
        " 5",
        "5 ",
        "'5'",
        "\"true\"",
        "[1]",
        "{a: 1}",
        "a: 1",
        "-",
        "---",
        "&anchor 5",
        "!!int 5",
        "1\n2",
    ] {
        assert_eq!(expand_value(json!({}), text), json!(text), "{text:?}");
    }
}

#[test]
fn numbers_json_cannot_represent_stay_strings() {
    for text in [".inf", "-.inf", ".nan"] {
        assert_eq!(expand_value(json!({}), text), json!(text), "{text:?}");
    }
}

#[test]
fn a_partial_expansion_at_an_untyped_position_stays_a_string() {
    let mut json = json!({ "port": "${env.PORT}0" });
    let vars = MapVariables(HashMap::from([("PORT".to_string(), "808".to_string())]));
    expand(
        &mut json,
        &providers(vars),
        None,
        &json!({}),
        &no_injections(),
    )
    .expect("should succeed");
    assert_eq!(json["port"], json!("8080"));
}

#[test]
fn free_form_map_values_resolve_like_yaml() {
    let schema = json!({
        "type": "object",
        "properties": {
            "config": { "type": "object", "additionalProperties": true },
        },
    });
    let json = expand_document(
        schema,
        json!({ "config": { "pageSize": "${env.SIZE}", "drafts": "${env.DRAFTS}" } }),
        &[("SIZE", "50"), ("DRAFTS", "false")],
    );
    assert_eq!(json["config"], json!({ "pageSize": 50, "drafts": false }));
}

#[test]
fn an_enumeration_without_a_type_keeps_the_expanded_text() {
    // Schema validation, not expansion, reports a value outside the enumeration.
    for schema in [
        json!({ "enum": ["1", "2"] }),
        json!({ "const": "1" }),
        json!({ "enum": [1, 2, null] }),
        json!({ "enum": [1, "a"] }),
    ] {
        assert_eq!(expand_value(schema.clone(), "1"), json!("1"), "{schema}");
        assert_eq!(expand_value(schema.clone(), "x"), json!("x"), "{schema}");
    }
    // A declared type still applies beside an enumeration.
    assert_eq!(
        expand_value(json!({ "type": "integer", "enum": [1, 2] }), "1"),
        json!(1)
    );
}

#[test]
fn a_constraint_type_lookup_does_not_read_keeps_untyped_text() {
    for schema in [
        json!({ "not": { "type": "integer" } }),
        json!({ "if": { "type": "string" }, "then": { "minLength": 3 } }),
        json!({ "minimum": 100 }),
        json!({ "pattern": "^[0-9]+$" }),
        json!({ "type": ["string", "integer"], "not": { "type": "integer" } }),
    ] {
        assert_eq!(expand_value(schema.clone(), "42"), json!("42"), "{schema}");
    }
}

#[test]
fn an_enclosing_constraint_type_lookup_does_not_read_keeps_untyped_text() {
    let listed = json!({ "value": {} });
    for object in [
        json!({ "unevaluatedProperties": { "type": "string" } }),
        json!({ "if": {}, "then": { "properties": { "value": { "type": "string" } } } }),
        json!({ "properties": listed, "not": { "properties": { "value": { "type": "integer" } } } }),
        json!({ "properties": listed, "dependentSchemas": { "value": { "properties": { "value": { "type": "string" } } } } }),
        json!({ "properties": listed, "const": { "value": "42" } }),
    ] {
        let schema = json!({ "type": "object", "properties": { "config": object } });
        let json = expand_document(
            schema.clone(),
            json!({ "config": { "value": "${env.VALUE}" } }),
            &[("VALUE", "42")],
        );
        assert_eq!(json["config"]["value"], json!("42"), "{schema}");
    }
}

#[test]
fn a_declared_type_applies_beside_constraints_type_lookup_does_not_read() {
    for schema in [
        json!({ "$dynamicRef": "#count", "type": "integer" }),
        json!({ "type": "integer", "not": { "const": 3 } }),
        json!({ "allOf": [{ "type": "integer" }, { "not": { "const": 3 } }] }),
    ] {
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "type": "object",
            "properties": { "value": schema },
            "$defs": { "Count": { "$dynamicAnchor": "count", "type": "integer" } },
        });
        let json = expand_document(
            schema.clone(),
            json!({ "value": "${env.VALUE}" }),
            &[("VALUE", "5")],
        );
        assert_eq!(json["value"], json!(5), "{schema}");
    }
    // Below an enclosing constraint too.
    let schema = json!({
        "type": "object",
        "properties": { "value": { "type": "integer" } },
        "unevaluatedProperties": { "type": "string" },
    });
    let json = expand_document(
        schema,
        json!({ "value": "${env.VALUE}" }),
        &[("VALUE", "5")],
    );
    assert_eq!(json["value"], json!(5));
}

#[test]
fn sibling_combinators_of_a_listed_property_are_checked_before_reading_yaml() {
    let listed = json!({ "value": {} });
    for (combinators, expected) in [
        // An enclosing `allOf` constrains the listed property it doesn't declare a type for.
        (
            json!({ "allOf": [{ "properties": { "value": { "enum": ["50"] } } }] }),
            json!("50"),
        ),
        // Annotation-only members leave the property unconstrained.
        (
            json!({ "allOf": [{ "description": "Free-form." }] }),
            json!(50),
        ),
    ] {
        let mut object = json!({ "type": "object", "properties": listed });
        object
            .as_object_mut()
            .unwrap()
            .extend(combinators.as_object().unwrap().clone());
        let json = expand_document(
            object.clone(),
            json!({ "value": "${env.VALUE}" }),
            &[("VALUE", "50")],
        );
        assert_eq!(json["value"], expected, "{object}");
    }
}

#[test]
fn sibling_combinators_of_a_type_array_are_checked_before_reading_yaml() {
    let narrowed = json!({ "type": ["string", "integer"], "allOf": [{ "type": "string" }] });
    assert_eq!(expand_value(narrowed, "42"), json!("42"));
    let annotated =
        json!({ "type": ["string", "integer"], "allOf": [{ "description": "Either." }] });
    assert_eq!(expand_value(annotated, "42"), json!(42));
    // A declared single type still applies beside combinators that constrain only values.
    let typed = json!({ "type": "integer", "anyOf": [{ "minimum": 0 }, { "maximum": -10 }] });
    assert_eq!(expand_value(typed, "42"), json!(42));
}

#[test]
fn a_declared_type_applies_beside_a_union_that_admits_it() {
    for combinator in ["anyOf", "oneOf"] {
        for schema in [
            json!({
                "type": "integer",
                combinator: [{ "type": "integer" }, { "type": "string" }],
            }),
            // `number` admits integers.
            json!({
                "type": "integer",
                combinator: [{ "type": "number" }, { "type": "string" }],
            }),
            // The same rule applies between `allOf` members.
            json!({
                "allOf": [
                    { "type": "integer" },
                    { combinator: [{ "type": "integer" }, { "type": "string" }] },
                ],
            }),
        ] {
            assert_eq!(expand_value(schema.clone(), "42"), json!(42), "{schema}");
        }
    }
}

#[test]
fn a_union_applies_beside_a_union_that_admits_it() {
    let schema = json!({
        "type": ["integer", "string"],
        "anyOf": [{ "type": "integer" }, { "type": "string" }, { "type": "boolean" }],
    });
    assert_eq!(expand_value(schema.clone(), "42"), json!(42));
    assert_eq!(expand_value(schema, "true"), json!("true"));
    // A declared integer beside a type array that admits it converts as an integer.
    let schema = json!({ "allOf": [{ "type": "integer" }, { "type": ["integer", "string"] }] });
    assert_eq!(expand_value(schema, "0042"), json!(42));
}

#[test]
fn boolean_unevaluated_keywords_do_not_constrain_a_value() {
    for unevaluated in [json!(false), json!(true)] {
        let schema = json!({
            "type": "object",
            "properties": { "value": {} },
            "unevaluatedProperties": unevaluated,
        });
        let json = expand_document(
            schema.clone(),
            json!({ "value": "${env.VALUE}" }),
            &[("VALUE", "42")],
        );
        assert_eq!(json["value"], json!(42), "{schema}");
    }
}

#[test]
fn a_union_with_a_non_scalar_alternative_stays_a_string() {
    let schema = json!({ "anyOf": [{ "type": "string" }, { "type": "object" }] });
    assert_eq!(expand_value(schema, "5"), json!("5"));
}

#[test]
fn a_union_with_an_alternative_that_accepts_anything_resolves_like_yaml() {
    let schema = json!({ "anyOf": [{ "type": "integer" }, {}] });
    assert_eq!(expand_value(schema, "5"), json!(5));
    let schema = json!({ "anyOf": [{ "type": "string" }, true] });
    assert_eq!(expand_value(schema, "false"), json!(false));
    // Such a union adds no constraint beside a declared type.
    let schema =
        json!({ "allOf": [{ "type": "integer" }, { "anyOf": [{ "type": "integer" }, {}] }] });
    assert_eq!(expand_value(schema, "0042"), json!(42));
    // Under `oneOf`, a value both alternatives accept would be invalid.
    let schema = json!({ "oneOf": [{ "type": "integer" }, {}] });
    assert_eq!(expand_value(schema, "5"), json!("5"));
}

#[test]
fn enclosing_alternatives_that_disagree_on_a_field_keep_it_a_string() {
    // An internally tagged enum: the tag, not the expanded text, selects the field's type.
    let schema = json!({
        "oneOf": [
            {
                "type": "object",
                "properties": { "kind": { "const": "number" }, "value": { "type": "integer" } },
            },
            {
                "type": "object",
                "properties": { "kind": { "const": "text" }, "value": { "type": "string" } },
            },
        ],
    });
    let json = expand_document(
        schema,
        json!({ "kind": "text", "value": "${env.VALUE}" }),
        &[("VALUE", "42")],
    );
    assert_eq!(json["value"], json!("42"));
}

#[test]
fn a_recursive_reference_keeps_the_expanded_text() {
    let schema = json!({
        "$schema": "https://json-schema.org/draft/2019-09/schema",
        "$recursiveAnchor": true,
        "type": "object",
        "properties": { "value": { "$recursiveRef": "#" } },
    });
    let json = expand_document(
        schema,
        json!({ "value": "${env.VALUE}" }),
        &[("VALUE", "50")],
    );
    assert_eq!(json["value"], json!("50"));
}

#[test]
fn a_listed_property_that_a_pattern_also_matches_keeps_untyped_text() {
    let patterns = json!({ "^value$": { "type": "string" } });
    for (property, expected) in [
        (json!({}), json!("50")),
        (json!({ "type": ["string", "integer"] }), json!("50")),
        // A declared scalar type still applies.
        (json!({ "type": "integer" }), json!(50)),
    ] {
        let schema = json!({
            "type": "object",
            "properties": { "value": property },
            "patternProperties": patterns,
        });
        let json = expand_document(
            schema.clone(),
            json!({ "value": "${env.VALUE}" }),
            &[("VALUE", "50")],
        );
        assert_eq!(json["value"], expected, "{schema}");
    }
}

#[test]
fn an_unlisted_name_takes_the_pattern_properties_schema() {
    // The shape `schemars` gives a map keyed by integers.
    let schema = json!({
        "type": "object",
        "patternProperties": { "^\\d+$": { "type": "integer" } },
        "additionalProperties": false,
    });
    let json = expand_document(schema, json!({ "1": "${env.COUNT}" }), &[("COUNT", "4")]);
    assert_eq!(json["1"], json!(4));

    let schema = json!({
        "type": "object",
        "patternProperties": { "^x-": { "type": "string" } },
    });
    let json = expand_document(
        schema,
        json!({ "x-count": "${env.COUNT}" }),
        &[("COUNT", "4")],
    );
    assert_eq!(json["x-count"], json!("4"));
}

#[test]
fn a_name_another_pattern_could_match_keeps_untyped_text() {
    let schema = json!({
        "type": "object",
        "patternProperties": { "^x-": {}, "^x-count$": { "type": "string" } },
    });
    let json = expand_document(
        schema,
        json!({ "x-count": "${env.COUNT}" }),
        &[("COUNT", "4")],
    );
    assert_eq!(json["x-count"], json!("4"));
}

#[test]
fn a_name_a_pattern_may_not_govern_keeps_its_text() {
    for schema in [
        // Without `additionalProperties: false`, a name may match no pattern.
        json!({ "patternProperties": { "^[0-9]+$": { "type": "integer" } } }),
        // `additionalProperties` doesn't apply to a name a pattern matches.
        json!({
            "additionalProperties": { "type": "integer" },
            "patternProperties": { "^x-": { "type": "string" } },
        }),
        // The first pattern may not be the one that matches.
        json!({
            "patternProperties": {
                "^[0-9]+$": { "type": "integer" },
                "^x-": { "type": "string" },
            },
            "additionalProperties": false,
        }),
    ] {
        let json = expand_document(
            schema.clone(),
            json!({ "x-name": "${env.NAME}" }),
            &[("NAME", "bob")],
        );
        assert_eq!(json["x-name"], json!("bob"), "{schema}");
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
fn an_all_of_ref_that_resolves_to_no_declared_kind_resolves_like_yaml() {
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
fn all_of_preserves_unsupported_and_ambiguous_members() {
    for member in [
        json!({ "type": "string" }),
        json!({ "allOf": [{ "type": "integer" }, { "type": "boolean" }] }),
        json!({ "oneOf": [{ "type": "integer" }, {}] }),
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
            &no_injections(),
        )
        .unwrap();
        assert_eq!(value["limit"], json!("0042"), "{schema}");
    }
}

#[test]
fn all_of_checks_both_sibling_disjunctions() {
    for (one_of, expected) in [
        (json!([{ "type": "boolean" }]), json!("0042")),
        // A union that admits the declared integer leaves it in force.
        (
            json!([{ "type": "integer" }, { "type": "string" }]),
            json!(42),
        ),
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
            &no_injections(),
        )
        .unwrap();
        assert_eq!(value["limit"], expected, "{schema}");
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
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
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
    expand(&mut json, &providers(vars), None, &schema, &no_injections()).expect("should succeed");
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

fn providers(provider: impl VariableProvider + 'static) -> Vec<Box<dyn VariableProvider>> {
    vec![Box::new(provider)]
}

/// Expands `document` against the root `schema`, with each `(name, value)` pair in `variables`
/// available as `${env.name}`.
fn expand_document(
    schema: serde_json::Value,
    mut document: serde_json::Value,
    variables: &[(&str, &str)],
) -> serde_json::Value {
    let variables = MapVariables(
        variables
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect(),
    );
    expand(
        &mut document,
        &providers(variables),
        None,
        &schema,
        &no_injections(),
    )
    .expect("should succeed");
    document
}

/// Expands `${env.VALUE}`, set to `text`, at a position whose schema is `schema`.
fn expand_value(schema: serde_json::Value, text: &str) -> serde_json::Value {
    let schema = json!({ "type": "object", "properties": { "value": schema } });
    expand_document(
        schema,
        json!({ "value": "${env.VALUE}" }),
        &[("VALUE", text)],
    )["value"]
        .take()
}

#[test]
fn direct_and_mutual_reference_cycles_leave_expansions_as_strings() {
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
        assert_eq!(value["count"], "4");
    }
}
