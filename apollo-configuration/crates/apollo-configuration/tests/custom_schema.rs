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

#[derive(Debug, Clone, JsonSchema, Deserialize)]
struct Extra {
    #[allow(unused)]
    extra_field: bool,
}

impl Validate for Extra {}

// Implement Configuration directly because the configuration macro adds deny_unknown_fields,
// which serde does not support with flatten.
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

      × "not-a-real-type" is not valid under any of the schemas listed in the 'anyOf' keyword
      ╰─▶ "not-a-real-type" is not valid under any of the schemas listed in the 'anyOf' keyword
    "#);
}

// Allow unknown fields in serde so these tests isolate JSON Schema validation.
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
    // Draft 7 ignores unevaluatedProperties; the default draft 2020-12 enforces it.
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
    // The reference passes the meta-schema check but cannot be resolved.
    let options =
        ParseYamlOptions::default().schema(json!({ "$ref": "urn:apollo:does-not-exist" }));

    let err = options
        .parse::<FlattenedConfig>("known_field: true\nextra_field: true")
        .expect_err("a schema that passes the meta-schema but will not compile is rejected");
    insta::assert_snapshot!(print_miette(&err), @"
    apollo::configuration::invalid_schema

      × the reference 'urn:apollo:does-not-exist' does not resolve in the supplied schema under the selected draft
      ╰─▶ the reference 'urn:apollo:does-not-exist' does not resolve in the supplied schema under the selected draft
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

#[test]
fn a_schema_declaring_a_custom_meta_schema_is_usable() {
    // `$schema` names no known draft, so only the meta-schema carried alongside it says what the
    // document means. Pinning a draft over it must still take effect.
    let schema = json!({
        "$schema": "https://apollo-configuration.test/meta",
        "$defs": {
            "Meta": {
                "$id": "https://apollo-configuration.test/meta",
                "$schema": "https://json-schema.org/draft/2020-12/schema",
                "$dynamicAnchor": "meta",
                "$ref": "https://json-schema.org/draft/2020-12/schema"
            }
        },
        "type": "object",
        "properties": { "known": { "type": "boolean" } }
    });
    let options = ParseYamlOptions::default().schema(schema.clone());

    options
        .parse::<DraftProbeConfig>("known: true")
        .expect("a document validates against its custom meta-schema");

    options
        .parse::<DraftProbeConfig>("known: 1")
        .expect_err("the schema still rejects a wrong type");

    ParseYamlOptions::default()
        .schema(schema)
        .draft(Draft::Draft7)
        .parse::<DraftProbeConfig>("known: true")
        .expect("a pinned draft overrides the declared meta-schema");
}
