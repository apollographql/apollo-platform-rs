//! A guard on the walk that finds secrets: every schema keyword `#[configuration]` can emit must
//! be one the walk knows how to descend.
//!
//! The walk fails quietly. A keyword it does not handle is not an error -- it records nothing,
//! which at runtime is indistinguishable from "there was no secret here", so a secret behind an
//! unhandled keyword prints in full. Nothing else in the suite notices that, because a test can
//! only check the shapes someone thought to write.
//!
//! This enumerates the keywords the generator actually produces and fails on any the walk does not
//! consult, so a `schemars` upgrade that emits a new shape is a failing test rather than a leak.

use apollo_configuration::configuration;
use apollo_configuration::export_json_schema;
use apollo_redaction::Redacted;
use serde_json::Value;
use std::collections::BTreeSet;

/// Keywords `secrets.rs` consults when deciding where to descend, or that carry no subschema and
/// so cannot hide one. Adding a keyword here is a claim that the walk handles it.
const HANDLED: &[&str] = &[
    // Descended by the walk.
    "properties",
    "additionalProperties",
    "patternProperties",
    "items",
    "prefixItems",
    "oneOf",
    "anyOf",
    "allOf",
    "$ref",
    "$defs",
    // Annotations and constraints: no subschema beneath them, so the walk has nothing to descend
    // into and no secret can sit under them unfound.
    //
    // This says nothing about the *messages* a validator builds from them. Several of these --
    // `minItems`, `maxItems`, `uniqueItems`, `minProperties`, `maxProperties` -- make `jsonschema`
    // serialize the whole container it rejected, secrets and all. That is a separate problem with
    // a separate defence: the `embeds_instance_subtree` list in `ConfigParser::parse_yaml`, which scrubs a
    // message whose label merely encloses a secret. Listing a keyword here is a claim about the
    // walk only.
    "$schema",
    "title",
    "description",
    "default",
    "type",
    "format",
    "enum",
    "const",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "minLength",
    "maxLength",
    "pattern",
    "minItems",
    "maxItems",
    "uniqueItems",
    "required",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
    "x-apollo-secret",
];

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

#[test]
fn every_keyword_the_generator_emits_is_one_the_walk_handles() {
    let mut found = BTreeSet::new();
    collect_keywords(&export_json_schema::<Everything>(), &mut found);
    collect_keywords(&export_json_schema::<Mode>(), &mut found);
    collect_keywords(&export_json_schema::<Flattened>(), &mut found);

    let handled: BTreeSet<&str> = HANDLED.iter().copied().collect();
    let unhandled: Vec<&String> = found
        .iter()
        .filter(|keyword| !handled.contains(keyword.as_str()))
        .collect();

    assert!(
        unhandled.is_empty(),
        "the generator emits schema keywords the secret walk does not handle: {unhandled:?}\n\
         Each one is a place a secret can sit without being found. Either teach `secrets.rs` to \
         descend it, or add it to HANDLED with a reason it cannot hide a subschema."
    );
}
