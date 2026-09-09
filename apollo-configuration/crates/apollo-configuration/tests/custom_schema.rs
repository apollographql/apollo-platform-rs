//! `ParseYamlOptions::schema` and `ParseYamlOptions::draft` let a caller see and influence what
//! `parse_yaml` validates against, instead of only the schema `export_json_schema` generates and
//! the draft it auto-detects.

use apollo_configuration::Configuration;
use apollo_configuration::Draft;
use apollo_configuration::ParseYamlOptions;
use apollo_configuration::Validate;
use apollo_configuration::export_json_schema;
use apollo_configuration::parse_yaml;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

mod common;
use common::print_miette;

/// Configuration a top-level type merges in with `#[serde(flatten)]`, standing in for the
/// built-in plugin configuration a router-shaped top-level type flattens. Its `Deserialize` impl
/// tolerates unknown fields, the way an open-ended plugin registry would.
#[derive(Debug, Clone, JsonSchema, Deserialize)]
struct Extra {
    #[allow(unused)]
    extra_field: bool,
}

impl Validate for Extra {}

/// A top-level type with a `#[serde(flatten)]` field. Serde refuses to combine `flatten` with
/// `deny_unknown_fields`, so this type implements [`Configuration`] directly instead of going
/// through the `#[configuration]` macro, which always adds `deny_unknown_fields`. Its generated
/// schema carries no `additionalProperties: false`.
#[derive(Debug, Clone, JsonSchema, Deserialize)]
struct FlattenedConfig {
    #[allow(unused)]
    known_field: bool,
    #[serde(flatten)]
    #[allow(unused)]
    extra: Extra,
}

impl Validate for FlattenedConfig {}
impl Configuration for FlattenedConfig {}

#[test]
fn without_a_schema_override_a_typo_in_a_flattened_top_level_key_is_silently_accepted() {
    parse_yaml::<FlattenedConfig>(
        "known_field: true\nextra_field: true\ntpyo_field: true",
        &Default::default(),
    )
    .expect("the generated schema has no additionalProperties: false to reject the typo");
}

#[test]
fn a_supplied_schema_is_used_in_place_of_the_generated_one() {
    let mut schema = export_json_schema::<FlattenedConfig>();
    schema
        .as_object_mut()
        .expect("a generated schema is a JSON object")
        .insert("additionalProperties".to_string(), json!(false));
    let options = ParseYamlOptions::default().schema(schema);

    options
        .parse::<FlattenedConfig>("known_field: true\nextra_field: true")
        .expect("known and flattened fields still validate");

    let err = options
        .parse::<FlattenedConfig>("known_field: true\nextra_field: true\ntpyo_field: true")
        .expect_err("the supplied schema's additionalProperties: false rejects the typo");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::schema

      × schema validation error
      ╰─▶ schema validation error

    Error: apollo::configuration::validation

      × Additional properties are not allowed ('tpyo_field' was unexpected)
       ╭─[3:1]
     2 │ extra_field: true
     3 │ tpyo_field: true
       · ─────┬────
       ·      ╰── Additional properties are not allowed ('tpyo_field' was unexpected)
       ╰────
    ");
}

#[test]
fn an_invalid_supplied_schema_is_an_error_not_a_panic() {
    let options = ParseYamlOptions::default().schema(json!({ "type": "not-a-real-type" }));

    let err = options
        .parse::<FlattenedConfig>("known_field: true\nextra_field: true")
        .expect_err("a schema that fails the meta-schema check is rejected");
    insta::assert_snapshot!(print_miette(&err), @r#"
    apollo::configuration::invalid_schema

      × "not-a-real-type" is not valid under any of the schemas listed in the
      │ 'anyOf' keyword
      ╰─▶ "not-a-real-type" is not valid under any of the schemas listed in the
          'anyOf' keyword
    "#);
}

/// A permissive type standing in for a caller's configuration struct: its own `Deserialize`
/// tolerates unknown fields, so unlocking or rejecting `extra` below comes entirely from the
/// supplied schema and the draft it's validated under, not from serde.
#[derive(Debug, Clone, JsonSchema, Deserialize)]
struct DraftProbeConfig {
    #[allow(unused)]
    known: bool,
}

impl Validate for DraftProbeConfig {}
impl Configuration for DraftProbeConfig {}

#[test]
fn the_selected_draft_controls_schema_validation() {
    for declaration in [None, Some("https://json-schema.org/draft/2020-12/schema")] {
        let mut schema = json!({
            "type": "object",
            "properties": {
                "known": { "type": "boolean" },
                "tuple": { "type": "array", "items": [{ "type": "string" }] }
            }
        });
        if let Some(declaration) = declaration {
            schema["$schema"] = json!(declaration);
        }
        let options = ParseYamlOptions::default()
            .schema(schema)
            .draft(Draft::Draft7);

        options
            .parse::<DraftProbeConfig>(indoc::indoc! {"
            known: true
            tuple: [hello]
        "})
            .expect("draft 7 accepts tuple-form items regardless of the declaration");

        let err = options
            .parse::<DraftProbeConfig>(indoc::indoc! {"
            known: true
            tuple: [42]
        "})
            .expect_err("draft 7 enforces the tuple item type");
        assert!(matches!(
            err,
            apollo_configuration::ConfigError::ValidationError(_)
        ));
    }
}

#[test]
fn a_schema_invalid_under_the_selected_draft_is_rejected() {
    let schema = json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "items": [{ "type": "string" }]
    });
    let err = ParseYamlOptions::default()
        .schema(schema)
        .draft(Draft::Draft202012)
        .parse::<DraftProbeConfig>("known: true")
        .expect_err("draft 2020-12 rejects tuple-form items");
    assert!(matches!(
        err,
        apollo_configuration::ConfigError::InvalidSchema(_)
    ));
}

#[test]
fn an_explicit_draft_overrides_auto_detection() {
    // `unevaluatedProperties` exists in draft 2019-09 and 2020-12 but not draft 7. A schema with
    // no `$schema` keyword is auto-detected as the newest draft `parse_yaml` supports, where the
    // keyword is enforced; forcing draft 7 makes it inert instead.
    let schema = json!({
        "type": "object",
        "properties": { "known": { "type": "boolean" } },
        "unevaluatedProperties": false
    });
    let instance = "known: true\nextra: true";

    ParseYamlOptions::default()
        .schema(schema.clone())
        .parse::<DraftProbeConfig>(instance)
        .expect_err("auto-detection enforces unevaluatedProperties under the default draft");

    ParseYamlOptions::default()
        .schema(schema)
        .draft(Draft::Draft7)
        .parse::<DraftProbeConfig>(instance)
        .expect("draft 7 has no unevaluatedProperties keyword to enforce");
}

#[test]
fn a_schema_no_validator_can_be_built_from_is_an_error_not_a_panic() {
    // The meta-schema only asks that `$ref` hold a string, so this schema passes the
    // meta-schema check. Compiling a validator from it then fails, because nothing resolves
    // the URI.
    let options =
        ParseYamlOptions::default().schema(json!({ "$ref": "urn:apollo:does-not-exist" }));

    let err = options
        .parse::<FlattenedConfig>("known_field: true\nextra_field: true")
        .expect_err("a schema that passes the meta-schema but will not compile is rejected");
    insta::assert_snapshot!(print_miette(&err), @r"
    apollo::configuration::invalid_schema

      × Resource 'urn:apollo:does-not-exist' is not present in a registry and
      │ retrieving it failed: Unknown scheme urn
      ╰─▶ Resource 'urn:apollo:does-not-exist' is not present in a registry and
          retrieving it failed: Unknown scheme urn
    ");
}

#[test]
fn a_draft_can_be_pinned_without_supplying_a_schema() {
    let options = ParseYamlOptions::default().draft(Draft::Draft7);

    options
        .parse::<DraftProbeConfig>("known: true")
        .expect("the generated schema validates under the pinned draft");

    options
        .parse::<DraftProbeConfig>("known: 1")
        .expect_err("the generated schema still rejects a wrong type under the pinned draft");
}
