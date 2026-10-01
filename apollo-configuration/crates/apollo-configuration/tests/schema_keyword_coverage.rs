//! A guard on the walk that finds secrets: every keyword a supported draft defines is classified
//! deliberately, and no keyword that applies a subschema can print a secret.
//!
//! The walk follows some keywords. A keyword it does not follow can still apply a subschema that
//! marks a value secret, so a node whose schema reaches a secret through such a keyword is redacted
//! whole. That makes an unclassified keyword safe but imprecise. These tests keep the
//! classification honest against the meta-schemas of drafts 4, 6, 7, 2019-09 and 2020-12, check
//! that the schemas `#[configuration]` generates never fall back to whole-node redaction, and run
//! a schema reaching a secret only through each subschema-applying keyword. Each of those runs
//! again with the secret behind a relative reference in a nested resource, beside a public decoy
//! that the same reference reaches from the outer base.

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::export_json_schema;
use apollo_redaction::Redacted;
use miette::Diagnostic as _;
use referencing::meta;
use serde_json::Value;
use serde_json::json;
mod common;
use common::print_miette;

/// Keywords the walk follows with their own semantics. `items` is followed in its single-schema
/// form only; its tuple form, from drafts before 2020-12, is unfollowed.
const FOLLOWED: &[&str] = &[
    "properties",
    "patternProperties",
    "additionalProperties",
    "unevaluatedProperties",
    "items",
    "prefixItems",
    "unevaluatedItems",
    "allOf",
    "anyOf",
    "oneOf",
    "if",
    "then",
    "else",
    "dependentSchemas",
    "dependencies",
    "$ref",
    "$dynamicRef",
    "$recursiveRef",
];

/// Keywords that never apply a subschema to the document. `$defs` and `definitions` hold schemas
/// that apply only where something references them.
///
/// This says nothing about the *messages* a validator builds from them. Several of these --
/// `minItems`, `maxItems`, `uniqueItems`, `minProperties`, `maxProperties` -- make `jsonschema`
/// serialize the whole container it rejected, secrets and all. That has a separate defence, which
/// scrubs a message whose label merely encloses a secret.
const INERT: &[&str] = &[
    "x-apollo-secret",
    "$schema",
    "$id",
    "id",
    "$anchor",
    "$dynamicAnchor",
    "$recursiveAnchor",
    "$vocabulary",
    "$comment",
    "$defs",
    "definitions",
    "title",
    "description",
    "default",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
    "type",
    "enum",
    "const",
    "multipleOf",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "maxItems",
    "minItems",
    "uniqueItems",
    "maxContains",
    "minContains",
    "maxProperties",
    "minProperties",
    "required",
    "dependentRequired",
    "format",
    "contentEncoding",
    "contentMediaType",
];

/// Keywords deliberately left unfollowed: a value they can mark secret is redacted whole.
const UNFOLLOWED: &[&str] = &[
    "not",
    "contains",
    "propertyNames",
    "additionalItems",
    "contentSchema",
];

/// Every keyword the bundled meta-schemas define, and whether its value holds a subschema.
fn meta_schema_keywords() -> BTreeMap<String, bool> {
    // A meta-schema writes "a schema here" as a reference back to itself or to its schema array.
    fn holds_subschema(definition: &Value) -> bool {
        match definition {
            Value::Object(entries) => entries.iter().any(|(keyword, value)| {
                matches!(keyword.as_str(), "$ref" | "$dynamicRef" | "$recursiveRef")
                    && matches!(
                        value.as_str(),
                        Some("#" | "#meta" | "#/definitions/schemaArray" | "#/$defs/schemaArray")
                    )
                    || holds_subschema(value)
            }),
            Value::Array(elements) => elements.iter().any(holds_subschema),
            _ => false,
        }
    }

    let meta_schemas = [
        &meta::DRAFT4,
        &meta::DRAFT6,
        &meta::DRAFT7,
        &meta::DRAFT201909,
        &meta::DRAFT201909_CORE,
        &meta::DRAFT201909_APPLICATOR,
        &meta::DRAFT201909_VALIDATION,
        &meta::DRAFT201909_META_DATA,
        &meta::DRAFT201909_FORMAT,
        &meta::DRAFT201909_CONTENT,
        &meta::DRAFT202012,
        &meta::DRAFT202012_CORE,
        &meta::DRAFT202012_APPLICATOR,
        &meta::DRAFT202012_UNEVALUATED,
        &meta::DRAFT202012_VALIDATION,
        &meta::DRAFT202012_META_DATA,
        &meta::DRAFT202012_FORMAT_ANNOTATION,
        &meta::DRAFT202012_FORMAT_ASSERTION,
        &meta::DRAFT202012_CONTENT,
    ];
    let mut keywords = BTreeMap::new();
    for meta_schema in meta_schemas {
        let properties = meta_schema["properties"]
            .as_object()
            .expect("a meta-schema lists its keywords under `properties`");
        for (keyword, definition) in properties {
            *keywords.entry(keyword.clone()).or_default() |= holds_subschema(definition);
        }
    }
    keywords
}

#[test]
fn every_meta_schema_keyword_is_classified_once() {
    let keywords = meta_schema_keywords();
    let lists = [
        ("FOLLOWED", FOLLOWED),
        ("INERT", INERT),
        ("UNFOLLOWED", UNFOLLOWED),
    ];
    for keyword in keywords.keys() {
        let classified: Vec<&str> = lists
            .iter()
            .filter(|(_, list)| list.contains(&keyword.as_str()))
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(
            classified.len(),
            1,
            "`{keyword}` must be in exactly one of FOLLOWED, INERT or UNFOLLOWED, found {classified:?}"
        );
    }
    for (name, list) in lists {
        for keyword in list {
            assert!(
                keywords.contains_key(*keyword) || *keyword == "x-apollo-secret",
                "{name} lists `{keyword}`, which no supported draft defines"
            );
        }
    }
    for keyword in INERT {
        assert!(
            !keywords.get(*keyword).copied().unwrap_or_default()
                || matches!(*keyword, "$defs" | "definitions"),
            "INERT lists `{keyword}`, but its meta-schema says it holds a subschema"
        );
    }
}

#[configuration]
struct Leaf {
    #[config(required)]
    secret: Redacted<String>,
    #[config(range(min = 1, max = 100))]
    port: u32,
}

#[configuration]
enum Mode {
    Direct {
        #[config(required)]
        token: Redacted<String>,
    },
    Pooled {
        size: u32,
    },
}

#[configuration]
struct Inline {
    secret: Redacted<String>,
}

#[configuration]
struct Flattened {
    #[serde(flatten)]
    inline: Inline,
    label: Option<String>,
}

#[configuration]
struct Everything {
    #[config(required)]
    leaf: Leaf,
    optional: Option<Leaf>,
    list: Vec<Leaf>,
    map: std::collections::HashMap<String, Redacted<String>>,
    mode: Option<Mode>,
    flattened: Option<Flattened>,
    recursive: Option<Box<Everything>>,
    duration: Option<apollo_configuration::types::Duration>,
    url: Option<apollo_configuration::types::Url>,
}

fn collect_keywords(value: &Value, into: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (key, sub) in map {
                into.insert(key.clone());
                // A schema's `properties`/`$defs`/`patternProperties` map keys are user-chosen
                // names, not keywords, so only their values are walked for further keywords.
                match key.as_str() {
                    "properties" | "$defs" | "patternProperties" => {
                        if let Value::Object(entries) = sub {
                            entries.values().for_each(|v| collect_keywords(v, into));
                        }
                    }
                    _ => collect_keywords(sub, into),
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|v| collect_keywords(v, into)),
        _ => {}
    }
}

/// Generated schemas never rely on whole-node redaction, so their public values stay readable.
#[test]
fn every_keyword_the_generator_emits_is_followed_or_inert() {
    let mut found = BTreeSet::new();
    collect_keywords(&export_json_schema::<Everything>(), &mut found);
    collect_keywords(&export_json_schema::<Mode>(), &mut found);
    collect_keywords(&export_json_schema::<Flattened>(), &mut found);

    let unfollowed: Vec<&String> = found
        .iter()
        .filter(|keyword| {
            !FOLLOWED.contains(&keyword.as_str()) && !INERT.contains(&keyword.as_str())
        })
        .collect();
    assert!(
        unfollowed.is_empty(),
        "the generator emits schema keywords the secret walk does not follow: {unfollowed:?}\n\
         A value under one of them is redacted whole. Teach the walk to follow it, or classify it \
         as inert if it cannot apply a subschema."
    );
}

#[configuration]
struct Config {
    #[allow(dead_code)]
    #[config(skip_validate)]
    value: Value,
}

/// The rendered diagnostic followed by the whole redacted document it carries.
fn rendered(schema: Value, yaml: &str) -> String {
    let error = ConfigParser::<Config>::builder()
        .schema(schema)
        .build()
        .unwrap()
        .parse_yaml(yaml)
        .unwrap_err();
    let source = error
        .source_code()
        .expect("the diagnostic carries the document");
    let document = source
        .read_span(&(0, 0).into(), 0, usize::MAX)
        .expect("readable document");
    let document = std::str::from_utf8(document.data()).expect("UTF-8 document");
    format!("{}\n{document}", print_miette(&error))
}

/// A root schema whose `value` is described by `value`, beside a public `port` that the document
/// gets wrong so that the document is invalid.
fn with_value(value: Value) -> Value {
    json!({"properties": {"value": value, "port": {"type": "integer"}}})
}

fn in_draft(draft: &str, mut schema: Value) -> Value {
    schema["$schema"] = json!(draft);
    schema
}

const DRAFT7: &str = "http://json-schema.org/draft-07/schema#";
const DRAFT201909: &str = "https://json-schema.org/draft/2019-09/schema";

/// A schema that reaches `secret` only through `keyword`, and the `value` to write against it. A
/// `public-note` beside the secret stays visible wherever the walk follows the keyword precisely.
fn reached_only_through(keyword: &str, secret: &Value) -> Option<(Value, &'static str)> {
    let secret = secret.clone();
    let token = json!({"properties": {"token": secret}});
    let entries = "{token: private-literal, note: public-note}";
    Some(match keyword {
        "properties" => (with_value(token), entries),
        "patternProperties" => (
            with_value(json!({"patternProperties": {"^tok": secret}})),
            "{token: private-literal}",
        ),
        "additionalProperties" => (
            with_value(json!({"properties": {"note": {}}, "additionalProperties": secret})),
            entries,
        ),
        "unevaluatedProperties" => (
            with_value(json!({"unevaluatedProperties": secret})),
            "{token: private-literal}",
        ),
        "items" => (with_value(json!({"items": secret})), "[private-literal]"),
        "items (tuple)" => (
            in_draft(DRAFT201909, with_value(json!({"items": [secret]}))),
            "[private-literal]",
        ),
        "prefixItems" => (
            with_value(json!({"prefixItems": [secret, {}]})),
            "[private-literal, public-note]",
        ),
        "unevaluatedItems" => (
            with_value(json!({"unevaluatedItems": secret})),
            "[private-literal]",
        ),
        "additionalItems" => (
            in_draft(
                DRAFT201909,
                with_value(json!({"items": [{}], "additionalItems": secret})),
            ),
            "[public, private-literal]",
        ),
        "contains" => (with_value(json!({"contains": secret})), "[private-literal]"),
        "propertyNames" => (
            with_value(json!({"propertyNames": secret})),
            "{private-literal: 1}",
        ),
        "not" => (with_value(json!({"not": secret})), "private-literal"),
        "contentSchema" => (
            with_value(json!({"contentMediaType": "application/json", "contentSchema": secret})),
            "private-literal",
        ),
        "allOf" | "anyOf" | "oneOf" => (with_value(json!({keyword: [token]})), entries),
        "if" => (with_value(json!({"if": token})), entries),
        "then" => (
            with_value(json!({"if": {"required": ["token"]}, "then": token})),
            entries,
        ),
        "else" => (
            with_value(json!({"if": {"required": ["absent"]}, "else": token})),
            entries,
        ),
        "dependentSchemas" => (
            with_value(json!({"dependentSchemas": {"token": token}})),
            entries,
        ),
        "dependencies" => (
            in_draft(
                DRAFT7,
                with_value(json!({"dependencies": {"token": token}})),
            ),
            entries,
        ),
        "$ref" => {
            let mut schema = with_value(json!({"$ref": "#/$defs/Token"}));
            schema["$defs"] = json!({"Token": token});
            (schema, entries)
        }
        "$dynamicRef" => {
            let mut schema = with_value(json!({"$dynamicRef": "#token"}));
            schema["$defs"] = json!({"Token": {"$dynamicAnchor": "token", "allOf": [token]}});
            (schema, entries)
        }
        "$recursiveRef" => (
            json!({
                "$schema": DRAFT201909,
                "$recursiveAnchor": true,
                "properties": {
                    "value": {"$recursiveRef": "#"},
                    "token": secret,
                    "port": {"type": "integer"}
                }
            }),
            entries,
        ),
        _ => return None,
    })
}

/// Every keyword that applies a subschema, with the tuple form of `items` as its own case.
fn applying_keywords() -> impl Iterator<Item = String> {
    meta_schema_keywords()
        .into_iter()
        .filter(|(keyword, holds)| *holds && !matches!(keyword.as_str(), "$defs" | "definitions"))
        .map(|(keyword, _)| keyword)
        .chain(["$ref", "$dynamicRef", "$recursiveRef", "items (tuple)"].map(String::from))
}

/// Checks that `schema` hides the secret written in `value` and keeps the public values visible
/// that the walk can keep for `keyword`. Returns whether the secret was printed.
fn leaks_through(keyword: &str, schema: Value, value: &str) -> bool {
    let report = rendered(schema, &format!("value: {value}\nport: public-port\n"));
    if report.contains("private-literal") {
        return true;
    }
    assert!(report.contains("[REDACTED]"), "{keyword}: {report}");
    assert!(report.contains("public-port"), "{keyword}: {report}");
    if FOLLOWED.contains(&keyword) && value.contains("public-note") {
        assert!(report.contains("public-note"), "{keyword}: {report}");
    }
    false
}

#[test]
fn a_secret_reached_only_through_any_applying_keyword_is_hidden() {
    let secret = json!({"type": "string", "x-apollo-secret": true});
    let mut leaks = Vec::new();
    for keyword in applying_keywords() {
        let (schema, value) = reached_only_through(&keyword, &secret)
            .unwrap_or_else(|| panic!("`{keyword}` applies a subschema but has no case here"));
        if leaks_through(&keyword, schema, value) {
            leaks.push(keyword);
        }
    }
    assert!(leaks.is_empty(), "secrets printed through {leaks:?}");
}

/// How a reference beneath the nested resource `nested/` names its target. Each resolves to the
/// secret from `nested/`, and to a public decoy from the outer base.
const SCOPED_REFERENCES: &[(&str, &str)] = &[
    ("$ref", "target"),
    ("$ref", "target#tok"),
    ("$dynamicRef", "target"),
];

/// The draft `schema` is read under, spelled as its `$schema`, or `None` for the default 2020-12.
fn draft_of(schema: &Value) -> Option<&str> {
    schema.get("$schema").and_then(Value::as_str)
}

/// A resource at `id` holding a string schema, also reachable at the anchor `tok`. Draft 7 spells
/// an anchor as a fragment-only `$id`, so there the anchor is a subschema of the resource.
fn scoped_target(draft: Option<&str>, id: &str, secret: bool) -> Value {
    let mut target = json!({"$id": id, "type": "string"});
    if secret {
        target["x-apollo-secret"] = json!(true);
    }
    if draft == Some(DRAFT7) {
        let mut anchored = target.clone();
        anchored["$id"] = json!("#tok");
        target["definitions"] = json!({"tok": anchored});
    } else {
        target["$anchor"] = json!("tok");
    }
    target
}

/// Puts `schema` under the absolute base `https://example.test/` with a public decoy at
/// `target` and the secret at `nested/target`, so a reference read from the wrong scope reaches
/// the decoy.
fn with_scoped_targets(mut schema: Value) -> Value {
    let draft = draft_of(&schema);
    let definitions = if draft == Some(DRAFT7) {
        "definitions"
    } else {
        "$defs"
    };
    let targets = json!({
        "Decoy": scoped_target(draft, "target", false),
        "Secret": scoped_target(draft, "nested/target", true),
    });
    schema["$id"] = json!("https://example.test/");
    match schema.get_mut(definitions).and_then(Value::as_object_mut) {
        Some(existing) => existing.extend(targets.as_object().unwrap().clone()),
        None => schema[definitions] = targets,
    }
    schema
}

/// Every case above again, with the secret reached through a relative reference beneath a nested
/// `$id`. The walk and the search under an unfollowed keyword must both resolve the reference
/// against `nested/`, not against the base outside it.
#[test]
fn a_secret_behind_a_nested_resource_scope_is_hidden_through_any_applying_keyword() {
    let mut leaks = Vec::new();
    for keyword in applying_keywords() {
        for (reference, target) in SCOPED_REFERENCES {
            let leaf = json!({"$id": "nested/", "allOf": [{*reference: target}]});
            let (schema, value) = reached_only_through(&keyword, &leaf)
                .unwrap_or_else(|| panic!("`{keyword}` applies a subschema but has no case here"));
            // `$dynamicRef` exists from draft 2020-12 on.
            if *reference == "$dynamicRef" && draft_of(&schema).is_some() {
                continue;
            }
            if leaks_through(&keyword, with_scoped_targets(schema), value) {
                leaks.push(format!("{keyword} via {reference} {target}"));
            }
        }
    }
    assert!(leaks.is_empty(), "secrets printed through {leaks:#?}");
}

#[test]
fn a_secret_definition_that_nothing_references_hides_nothing() {
    let mut schema = with_value(json!({}));
    schema["$defs"] = json!({"Token": {"properties": {"token": {"x-apollo-secret": true}}}});
    schema["definitions"] = schema["$defs"].clone();
    let report = rendered(schema, "value: {token: public-token}\nport: public-port\n");
    assert!(report.contains("public-token"), "{report}");
    assert!(!report.contains("[REDACTED]"), "{report}");
}
