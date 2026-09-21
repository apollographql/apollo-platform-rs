use apollo_configuration::{ConfigParser, Draft, configuration};
use indoc::indoc;
use serde_json::{Value, json};

mod common;
use common::print_miette;

/// The `child` resource reached four ways: inlined, and through each of three references to it.
/// It is emitted exactly once either way, since two copies would both claim
/// `https://example.test/config/child/`.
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
    let (defs, value) = match reference {
        None => (json!({}), child),
        Some(target) => (
            json!({"Child": child, "Bridge": {"$ref": "child/"}}),
            json!({"$ref": target}),
        ),
    };
    json!({
        "$id": "https://example.test/config/",
        "$defs": defs,
        "type": "object",
        "properties": {"value": value}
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
        let error = ConfigParser::<Config>::builder()
            .schema(scoped_schema(reference))
            .build()
            .unwrap()
            .parse_yaml(indoc! {"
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
        let config = ConfigParser::<Config>::builder()
            .schema(scoped_schema(reference))
            .add_variables(MapVariables(HashMap::from([(
                "PORT".into(),
                "8080".into(),
            )])))
            .build()
            .unwrap()
            .parse_yaml(indoc! {"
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
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .inject([Injection::env(&["value"], json!(987654321), "TEST_SECRET")])
        .build()
        .unwrap()
        .parse_yaml("{}")
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("987654321"), "{report}");
    assert!(report.contains("TEST_SECRET"), "{report}");
}

#[test]
fn a_container_mismatch_redacts_secrets_beneath_scoped_references() {
    let error = ConfigParser::<Config>::builder()
        .schema(scoped_schema(Some("child/")))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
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
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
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
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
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
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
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
            let mut builder = ConfigParser::<Config>::builder();
            if explicit {
                builder = builder.draft(draft);
            } else {
                schema["$schema"] = json!(uri);
            }
            let parser = builder
                .schema(schema)
                .add_variables(MapVariables(HashMap::from([("VALUE".into(), "42".into())])))
                .build()
                .unwrap();
            let config = parser.parse_yaml("value: ${env.VALUE}").unwrap();
            assert_eq!(config.value, json!(42), "{uri}, explicit={explicit}");

            let error = parser.parse_yaml("value: private-literal").unwrap_err();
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
        let parser = ConfigParser::<Config>::builder()
            .draft(Draft::Draft7)
            .schema(schema)
            .build()
            .unwrap();

        let error = parser
            .parse_yaml(indoc! {"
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
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "properties": {"value": {"$ref": "#/definitions/Missing"}}
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);

    assert!(
        report.contains("apollo::configuration::invalid_schema"),
        "{report}"
    );
}

// `hops` includes the reference on `value` and those in definitions.
fn reference_chain(hops: usize, terminal: Value) -> Value {
    let mut definitions = serde_json::Map::new();
    for index in 0..hops {
        let node = if index + 1 == hops {
            terminal.clone()
        } else {
            json!({"$ref": format!("#/$defs/Link{}", index + 1)})
        };
        definitions.insert(format!("Link{index}"), node);
    }
    json!({
        "$defs": definitions,
        "type": "object",
        "properties": {"value": {"$ref": "#/$defs/Link0"}}
    })
}

#[test]
fn long_reference_chains_coerce_and_redact_terminal_schemas() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    for hops in [31, 32, 33, 128] {
        for (kind, text, expected) in [
            ("integer", "8080", json!(8080)),
            ("number", "1.25", json!(1.25)),
            ("boolean", "true", json!(true)),
        ] {
            let parser = ConfigParser::<Config>::builder()
                .schema(reference_chain(
                    hops,
                    json!({"type": kind, "x-apollo-secret": true}),
                ))
                .add_variables(MapVariables(HashMap::from([("VALUE".into(), text.into())])))
                .build()
                .unwrap();
            let config = parser
                .parse_yaml("value: ${env.VALUE}")
                .unwrap_or_else(|error| panic!("{hops} hops, {kind}: {error}"));
            assert_eq!(config.value, expected, "{hops} hops, {kind}");

            let error = parser.parse_yaml("value: private-literal").unwrap_err();
            let report = print_miette(&error);
            assert!(!report.contains("private-literal"), "{hops} hops: {report}");
            assert!(report.contains("[REDACTED]"), "{hops} hops: {report}");
        }
    }
}

#[test]
fn long_public_reference_chains_are_not_redacted() {
    for hops in [31, 32, 33, 128] {
        let parser = ConfigParser::<Config>::builder()
            .schema(reference_chain(hops, json!({"type": "integer"})))
            .build()
            .unwrap();
        let error = parser
            .parse_yaml("value: public-invalid-value")
            .unwrap_err();
        let report = print_miette(&error);
        assert!(
            report.contains("public-invalid-value"),
            "{hops} hops: {report}"
        );
        assert!(!report.contains("[REDACTED]"), "{hops} hops: {report}");
    }
}

#[test]
fn unindexed_resource_diagnostic_does_not_assume_an_external_reference() {
    for definitions in [
        json!({}),
        json!({"Child": {
            "$id": "https://example.test/child", "type": "integer"
        }}),
    ] {
        let error = ConfigParser::<Config>::builder()
            .draft(Draft::Draft7)
            .schema(json!({
                "$defs": definitions,
                "properties": {"value": {"$ref": "https://example.test/child"}}
            }))
            .build()
            .unwrap_err();
        let report = print_miette(&error);
        assert!(report.contains("https://example.test/child"), "{report}");
        assert!(report.contains("does not resolve"), "{report}");
        assert!(!report.contains("references must point inside"), "{report}");
    }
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
    let parser = ConfigParser::<Config>::builder()
        .draft(Draft::Draft7)
        .schema(schema)
        .build()
        .unwrap();

    let error = parser
        .parse_yaml(indoc! {"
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
fn two_resources_claiming_one_id_are_rejected() {
    // Whichever twin a reference selects is arbitrary, so `x-apollo-secret` on the other would be
    // dropped and the value printed in the clear. The schema is refused instead.
    let twin = |secret: bool| {
        json!({
            "$id": "https://example.test/dup/",
            "$defs": {"Secret": {"type": "string", "x-apollo-secret": secret}},
            "type": "object",
            "properties": {"password": {"$ref": "#/$defs/Secret"}}
        })
    };
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {"Unused": twin(true)},
            "type": "object",
            "properties": {"value": twin(false)}
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);

    assert!(
        report.contains("apollo::configuration::invalid_schema"),
        "{report}"
    );
    assert!(report.contains("https://example.test/dup/"), "{report}");
    assert!(!report.contains("private-literal"), "{report}");
}

#[test]
fn one_id_string_in_two_scopes_is_not_a_duplicate() {
    // Both nested resources say `$id: "dup/"`, resolving to `config/dup/` and `config/a/dup/`.
    let nested = |secret: bool| {
        json!({
            "$id": "dup/",
            "$defs": {"Secret": {"type": "string", "x-apollo-secret": secret}},
            "type": "object",
            "properties": {
                "password": {"$ref": "#/$defs/Secret"},
                "port": {"type": "integer"}
            }
        })
    };
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "type": "object",
            "properties": {
                "value": nested(true),
                "other": {"$id": "a/", "properties": {"inner": nested(false)}}
            }
        }))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              password: private-literal
              port: invalid-port
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(
        !report.contains("apollo::configuration::invalid_schema"),
        "{report}"
    );
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("invalid-port"), "{report}");
}

#[test]
fn bundled_resources_resolve_relative_ids_and_fragments_in_their_own_scopes() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    let schema: Value =
        serde_json::from_str(include_str!("fixtures/bundled-resources.json")).unwrap();
    let parser = ConfigParser::<Config>::builder()
        .schema(schema)
        .add_variables(MapVariables(HashMap::from([
            ("COUNT".into(), "8080".into()),
            ("ENABLED".into(), "true".into()),
        ])))
        .build()
        .unwrap();
    let config = parser
        .parse_yaml(indoc! {"
        value:
          left:
            count: ${env.COUNT}
            mirror: ${env.COUNT}
          right:
            enabled: ${env.ENABLED}
            mirror: ${env.ENABLED}
    "})
        .unwrap();
    assert_eq!(
        config.value,
        json!({
            "left": {"count": 8080, "mirror": 8080},
            "right": {"enabled": true, "mirror": true}
        })
    );
    let error = parser
        .parse_yaml(indoc! {"
        value:
          left:
            count: private-count
            mirror: private-mirror
          right:
            enabled: public-enabled
            mirror: public-mirror
    "})
        .unwrap_err();
    let report = print_miette(&error);
    assert!(!report.contains("private-count"), "{report}");
    assert!(!report.contains("private-mirror"), "{report}");
    assert!(report.contains("public-enabled"), "{report}");
    assert!(report.contains("public-mirror"), "{report}");
}

#[test]
fn different_id_spellings_can_claim_the_same_resource_uri() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {
                "Relative": {"$id": "child", "type": "integer"},
                "Absolute": {"$id": "https://example.test/config/child", "type": "boolean"}
            }
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);
    assert!(
        report.contains("two schemas resolve to the id 'https://example.test/config/child'"),
        "{report}"
    );
}

#[test]
fn two_schemas_claiming_one_anchor_name_are_refused() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "type": "object",
            "$defs": {
                "Secret": {"$anchor": "Shared", "type": "integer", "x-apollo-secret": true},
                "Plain": {"$anchor": "Shared", "type": "integer", "maximum": 1}
            },
            "properties": {"value": {"$ref": "#Shared"}}
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);
    assert!(report.contains("claim the anchor 'Shared'"), "{report}");
}

/// `custom` is not a keyword any draft recognizes as holding subschemas, so only following the
/// `$ref` that names it reaches its anchor. Ambiguity checking must follow references too, not
/// just structural containment, or a secret anchor placed there could silently lose to a public
/// one of the same name.
#[test]
fn an_anchor_reachable_only_through_a_reference_still_collides() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "type": "object",
            "$defs": {
                "Public": {"$anchor": "Shared", "type": "integer"},
                "Unused": {"$ref": "#/custom/Secret"}
            },
            "custom": {
                "Secret": {"$anchor": "Shared", "type": "integer", "x-apollo-secret": true}
            },
            "properties": {"value": {"$ref": "#Shared"}}
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);
    assert!(report.contains("claim the anchor 'Shared'"), "{report}");
}

/// A reference that resolves and a sibling reference on the same node that does not must not
/// silently drop the resolved edge: the dropped edge could have been the one reaching a
/// reference-only anchor that collides with another, so an incomplete scan is rejected outright.
#[test]
fn a_resolved_reference_beside_an_unresolved_one_is_not_silently_dropped() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "type": "object",
            "$defs": {
                "Public": {"$anchor": "Shared", "type": "integer"},
                "Unused": {"$ref": "#/custom/Secret", "$dynamicRef": "#missing"}
            },
            "custom": {
                "Secret": {"$anchor": "Shared", "type": "integer", "x-apollo-secret": true}
            },
            "properties": {"value": {"$ref": "#Shared"}}
        }))
        .build()
        .unwrap_err();
    let report = print_miette(&error);
    assert!(
        report.contains("apollo::configuration::invalid_schema"),
        "{report}"
    );
    assert!(
        report.contains(
            "the reference '#missing' does not resolve in the supplied schema under the selected \
             draft"
        ),
        "{report}"
    );
}

#[test]
fn one_schema_may_spell_the_same_name_as_both_anchor_kinds() {
    let config = ConfigParser::<Config>::builder()
        .schema(json!({
            "type": "object",
            "$defs": {
                "Count": {"$anchor": "Count", "$dynamicAnchor": "Count", "type": "integer"}
            },
            "properties": {"value": {"$ref": "#Count"}}
        }))
        .build()
        .unwrap()
        .parse_yaml("value: 7")
        .expect("distinct anchor kinds on one node name a single location");
    assert_eq!(config.value, json!(7));
}

/// Renders the diagnostic for `yaml`, where `value` holds a secret and `port` a public value the
/// document gets wrong.
fn rendered(schema: Value, yaml: &str) -> String {
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .unwrap_err();
    print_miette(&error)
}

/// A string schema at `target`, secret when `secret` is set. `id` names the identifier keyword,
/// which draft 4 spells `id`.
fn scope_target(id: &str, target: &str, secret: bool) -> Value {
    let mut schema = json!({id: target, "type": "string"});
    if secret {
        schema["x-apollo-secret"] = json!(true);
    }
    schema
}

/// Draft 4 names a resource with `id`. A relative reference beneath it resolves against that `id`
/// whether the walk follows the keyword above it or not, so the public decoy at the outer base is
/// never mistaken for the secret.
#[test]
fn a_draft_4_id_scopes_the_references_beneath_it() {
    let nested = json!({"id": "nested/", "allOf": [{"$ref": "target"}]});
    for (keyword, value) in [
        ("not", json!({"not": {"properties": {"token": nested}}})),
        (
            "allOf",
            json!({"allOf": [{"properties": {"token": nested}}]}),
        ),
        ("properties", json!({"properties": {"token": nested}})),
    ] {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-04/schema#",
            "id": "https://example.test/",
            "definitions": {
                "Decoy": scope_target("id", "target", false),
                "Secret": scope_target("id", "nested/target", true)
            },
            "properties": {"value": value, "port": {"type": "integer"}}
        });
        let report = rendered(
            schema,
            "value: {token: private-literal}\nport: public-port\n",
        );
        assert!(!report.contains("private-literal"), "{keyword}: {report}");
        assert!(report.contains("public-port"), "{keyword}: {report}");
    }
}

/// Before draft 2019-09, a `$ref` replaces every keyword beside it, `$id` included, so the
/// reference resolves against the outer base. Reading it against the sibling `$id` instead would
/// reach the public schema here and print the secret the validator applies.
#[test]
fn a_draft_7_id_beside_a_ref_does_not_scope_it() {
    let nested = json!({"$id": "nested/", "$ref": "target"});
    for (keyword, value) in [
        ("not", json!({"not": {"properties": {"token": nested}}})),
        ("properties", json!({"properties": {"token": nested}})),
    ] {
        let schema = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "$id": "https://example.test/",
            "definitions": {
                "Secret": scope_target("$id", "target", true),
                "Public": scope_target("$id", "nested/target", false)
            },
            "properties": {"value": value, "port": {"type": "integer"}}
        });
        let report = rendered(
            schema,
            "value: {token: private-literal}\nport: public-port\n",
        );
        assert!(!report.contains("private-literal"), "{keyword}: {report}");
        assert!(report.contains("public-port"), "{keyword}: {report}");
    }
}

/// A JSON pointer into the middle of a resource lands in that resource's scope, so a relative
/// reference at the pointer's target resolves against the `$id` the pointer passed through.
#[test]
fn a_pointer_through_a_nested_id_keeps_its_scope() {
    let pointer = json!({"$ref": "#/$defs/Nested/properties/token"});
    for (keyword, value) in [
        ("not", json!({"not": {"properties": {"token": pointer}}})),
        ("properties", json!({"properties": {"token": pointer}})),
    ] {
        let schema = json!({
            "$id": "https://example.test/",
            "$defs": {
                "Decoy": scope_target("$id", "target", false),
                "Secret": scope_target("$id", "nested/target", true),
                "Nested": {"$id": "nested/", "properties": {"token": {"$ref": "target"}}}
            },
            "properties": {"value": value, "port": {"type": "integer"}}
        });
        let report = rendered(
            schema,
            "value: {token: private-literal}\nport: public-port\n",
        );
        assert!(!report.contains("private-literal"), "{keyword}: {report}");
        assert!(report.contains("public-port"), "{keyword}: {report}");
    }
}

/// A document container of the wrong shape is redacted whole when its schema holds a secret. That
/// search resolves references beneath a nested `$id` against it, not against the outer base.
#[test]
fn a_container_mismatch_finds_a_secret_beneath_a_nested_id() {
    let schema = json!({
        "$id": "https://example.test/",
        "$defs": {
            "Decoy": scope_target("$id", "target", false),
            "Secret": scope_target("$id", "nested/target", true)
        },
        "properties": {
            "value": {"$id": "nested/", "properties": {"token": {"$ref": "target"}}},
            "port": {"type": "integer"}
        }
    });
    let report = rendered(schema, "value: [private-literal]\nport: public-port\n");
    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("public-port"), "{report}");
}

#[test]
fn dynamic_ref_redacts_a_nested_secret_in_another_resource() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {
                "Credentials": {
                    "$id": "credentials",
                    "$dynamicAnchor": "value",
                    "type": "object",
                    "properties": {
                        "password": {
                            "type": "integer",
                            "x-apollo-secret": true
                        },
                        "port": {"type": "integer"}
                    }
                }
            },
            "type": "object",
            "properties": {
                "value": {"$dynamicRef": "credentials#value"}
            }
        }))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              password: private-literal
              port: public-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("public-literal"), "{report}");
}

#[test]
fn dynamic_ref_uses_the_nearest_dynamic_scope() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {
                "Node": {
                    "$id": "node",
                    "$dynamicAnchor": "node",
                    "type": "object",
                    "properties": {
                        "child": {"$dynamicRef": "#node"},
                        "port": {"type": "integer"}
                    }
                },
                "SecretNode": {
                    "$id": "secret-node",
                    "$dynamicAnchor": "node",
                    "$ref": "node",
                    "properties": {
                        "password": {
                            "type": "integer",
                            "x-apollo-secret": true
                        }
                    }
                }
            },
            "type": "object",
            "properties": {"value": {"$ref": "secret-node"}}
        }))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              child:
                password: private-literal
                port: public-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("public-literal"), "{report}");
}

#[test]
fn recursive_ref_redacts_nested_values_and_terminates() {
    let error = ConfigParser::<Config>::builder()
        .draft(Draft::Draft201909)
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {
                "Node": {
                    "$id": "node",
                    "$recursiveAnchor": true,
                    "type": "object",
                    "properties": {
                        "password": {
                            "type": "integer",
                            "x-apollo-secret": true
                        },
                        "port": {"type": "integer"},
                        "child": {"$recursiveRef": "#"}
                    }
                }
            },
            "type": "object",
            "properties": {"value": {"$ref": "node"}}
        }))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              child:
                password: private-literal
                port: public-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("public-literal"), "{report}");
}

#[test]
fn dynamic_ref_is_not_applied_to_draft7() {
    let error = ConfigParser::<Config>::builder()
        .draft(Draft::Draft7)
        .schema(json!({
            "definitions": {
                "Secret": {
                    "$id": "#Secret",
                    "type": "integer",
                    "x-apollo-secret": true
                }
            },
            "properties": {
                "value": {
                    "$dynamicRef": "#Secret",
                    "type": "integer"
                }
            }
        }))
        .build()
        .unwrap()
        .parse_yaml("value: public-literal")
        .unwrap_err();
    let report = print_miette(&error);

    assert!(report.contains("public-literal"), "{report}");
    assert!(!report.contains("[REDACTED]"), "{report}");
}

fn rendered_under(draft: Draft, value: Value) -> String {
    let error = ConfigParser::<Config>::builder()
        .draft(draft)
        .schema(json!({
            "$id": "https://example.test/config",
            "$defs": {
                "Secret": {
                    "$id": "https://example.test/secret",
                    "type": "integer",
                    "x-apollo-secret": true
                }
            },
            "properties": {"value": value}
        }))
        .build()
        .unwrap()
        .parse_yaml("value: some-literal")
        .unwrap_err();
    print_miette(&error)
}

#[test]
fn dynamic_ref_marks_secrets_only_in_draft_2020_12() {
    let value = json!({"$dynamicRef": "https://example.test/secret", "type": "integer"});
    let report = rendered_under(Draft::Draft202012, value.clone());
    assert!(!report.contains("some-literal"), "{report}");

    let report = rendered_under(Draft::Draft201909, value);
    assert!(report.contains("some-literal"), "{report}");
}

#[test]
fn recursive_ref_marks_secrets_only_in_draft_2019_09() {
    let value = json!({"$recursiveRef": "https://example.test/secret", "type": "integer"});
    let report = rendered_under(Draft::Draft201909, value.clone());
    assert!(!report.contains("some-literal"), "{report}");

    let report = rendered_under(Draft::Draft202012, value);
    assert!(report.contains("some-literal"), "{report}");
}

/// A direct or mutual dynamic-reference cycle reaches no secret mark here, so the indexing walk
/// must terminate rather than loop forever, and no actual secret is in reach to leak.
#[test]
fn dynamic_reference_cycles_terminate_without_a_secret_mark() {
    let direct = json!({
        "$dynamicAnchor": "loop",
        "$dynamicRef": "#loop"
    });
    let mutual = json!({
        "$id": "https://example.test/config/",
        "$defs": {
            "A": {
                "$id": "a",
                "$dynamicAnchor": "A",
                "$dynamicRef": "b#B"
            },
            "B": {
                "$id": "b",
                "$dynamicAnchor": "B",
                "$dynamicRef": "a#A"
            }
        },
        "$dynamicRef": "a#A"
    });

    for value_schema in [direct, mutual] {
        let error = ConfigParser::<Config>::builder()
            .schema(json!({
                "type": "object",
                "properties": {
                    "value": value_schema,
                    "port": {"type": "integer"}
                }
            }))
            .build()
            .unwrap()
            .parse_yaml(indoc! {"
                value: private-literal
                port: public-literal
            "})
            .unwrap_err();
        let report = print_miette(&error);

        assert!(report.contains("private-literal"), "{report}");
        assert!(!report.contains("[REDACTED]"), "{report}");
        assert!(report.contains("public-literal"), "{report}");
    }
}

#[test]
fn different_nodes_cannot_share_dynamic_anchor_names() {
    for (first_keyword, second_keyword) in [
        ("$dynamicAnchor", "$dynamicAnchor"),
        ("$anchor", "$dynamicAnchor"),
    ] {
        let error = ConfigParser::<Config>::builder()
            .schema(json!({
                "$id": "https://example.test/config/",
                "$defs": {
                    "Secret": {
                        first_keyword: "duplicate",
                        "x-apollo-secret": true
                    },
                    "Public": {second_keyword: "duplicate"}
                },
                "properties": {"value": {"$ref": "#duplicate"}}
            }))
            .build()
            .unwrap_err();
        let report = print_miette(&error);

        assert!(report.contains("claim the anchor 'duplicate'"), "{report}");
        assert!(
            report.contains("apollo::configuration::invalid_schema"),
            "{report}"
        );
    }
}

fn nested_dynamic_anchor_schema() -> Value {
    json!({
        "$id": "https://example.test/config/",
        "$defs": {
            "Base": {
                "$id": "base",
                "$defs": {
                    "Node": {
                        "$dynamicAnchor": "node",
                        "type": "object",
                        "properties": {
                            "child": {"$dynamicRef": "#node"},
                            "port": {"type": "integer"}
                        }
                    }
                }
            },
            "Extended": {
                "$id": "extended",
                "$defs": {
                    "Node": {
                        "$dynamicAnchor": "node",
                        "$ref": "base#node",
                        "properties": {
                            "password": {
                                "type": "integer",
                                "x-apollo-secret": true
                            }
                        }
                    }
                }
            }
        },
        "properties": {
            "value": {"$ref": "extended#node"},
            "public": {"type": "integer"}
        }
    })
}

#[test]
fn nested_dynamic_anchors_keep_their_declaring_resource() {
    let config = ConfigParser::<Config>::builder()
        .schema(nested_dynamic_anchor_schema())
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              child:
                password: 1
                port: 1
        "})
        .unwrap();

    assert_eq!(config.value["child"]["password"], json!(1));
    assert_eq!(config.value["child"]["port"], json!(1));
}

#[test]
fn nested_dynamic_anchors_preserve_secret_and_public_diagnostics() {
    let error = ConfigParser::<Config>::builder()
        .schema(nested_dynamic_anchor_schema())
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            value:
              password: private-literal
            public: public-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
    assert!(report.contains("public-literal"), "{report}");
}

/// `const`/`examples` hold instance data, not schemas: an object shaped like an anchor declaration
/// there must not be indexed as one, or a value an author controls could collide with a real anchor.
#[test]
fn anchor_shaped_instance_data_is_not_indexed_as_a_schema() {
    let config = ConfigParser::<Config>::builder()
        .schema(json!({
            "$defs": {
                "Value": {"$anchor": "duplicate", "type": "integer"},
                "Metadata": {
                    "const": {"$anchor": "duplicate"},
                    "examples": [{"$anchor": "duplicate"}]
                }
            },
            "properties": {"value": {"$ref": "#duplicate"}}
        }))
        .build()
        .unwrap()
        .parse_yaml("value: 1")
        .unwrap();

    assert_eq!(config.value, json!(1));
}

/// Secret discovery does not track which dynamic scope a `$dynamicRef` is actually evaluated in,
/// so two resources that happen to declare the same `$dynamicAnchor` name are, conservatively,
/// each treated as a possible target of either reference. That direction is safe: it can only
/// redact a public field alongside a real secret, never the reverse.
#[test]
fn equal_dynamic_anchor_names_in_distinct_resources_are_conservatively_redacted_together() {
    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$id": "https://example.test/config/",
            "$defs": {
                "Secret": {
                    "$id": "secret",
                    "$dynamicAnchor": "value",
                    "type": "integer",
                    "x-apollo-secret": true
                },
                "Public": {
                    "$id": "public",
                    "$dynamicAnchor": "value",
                    "type": "integer"
                }
            },
            "type": "object",
            "properties": {
                "secret": {"$dynamicRef": "secret#value"},
                "public": {"$dynamicRef": "public#value"}
            }
        }))
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            secret: private-literal
            public: public-literal
        "})
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("private-literal"), "{report}");
    assert!(!report.contains("public-literal"), "{report}");
    assert!(report.contains("[REDACTED]"), "{report}");
}

#[test]
fn explicit_draft_selection_gates_dynamic_reference_coercion() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    let schema = json!({
        "$defs": {
            "Count": {
                "$dynamicAnchor": "count",
                "type": "string"
            }
        },
        "properties": {"value": {"$dynamicRef": "#count"}}
    });
    let variables = || MapVariables(HashMap::from([("COUNT".to_owned(), "42".to_owned())]));

    let modern_parser = ConfigParser::<Config>::builder()
        .draft(Draft::Draft202012)
        .schema(schema.clone())
        .add_variables(variables())
        .build()
        .unwrap();
    let modern = modern_parser.parse_yaml("value: ${env.COUNT}").unwrap();
    assert_eq!(modern.value, json!("42"));

    // `$dynamicRef` is not a draft 7 keyword, so under draft 7 the position declares nothing and
    // the text takes its plain YAML reading instead of the string type behind the reference.
    let draft7_parser = ConfigParser::<Config>::builder()
        .draft(Draft::Draft7)
        .schema(schema)
        .add_variables(variables())
        .build()
        .unwrap();
    let draft7 = draft7_parser.parse_yaml("value: ${env.COUNT}").unwrap();
    assert_eq!(draft7.value, json!(42));
}

#[test]
fn failed_dynamic_reference_coercion_does_not_expose_a_secret() {
    use apollo_configuration::expansion::MapVariables;
    use std::collections::HashMap;

    let error = ConfigParser::<Config>::builder()
        .schema(json!({
            "$defs": {
                "Secret": {
                    "$dynamicAnchor": "secret",
                    "type": "integer",
                    "x-apollo-secret": true
                }
            },
            "properties": {"value": {"$dynamicRef": "#secret"}}
        }))
        .add_variables(MapVariables(HashMap::from([(
            "SECRET".to_owned(),
            "not-a-number-secret".to_owned(),
        )])))
        .build()
        .unwrap()
        .parse_yaml("value: ${env.SECRET}")
        .unwrap_err();
    let report = print_miette(&error);

    assert!(!report.contains("not-a-number-secret"), "{report}");
    assert!(report.contains("${env.SECRET}"), "{report}");
}
