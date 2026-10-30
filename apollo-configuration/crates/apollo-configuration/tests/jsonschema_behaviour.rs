//! Pins the `jsonschema` behaviour that expansion typing relies on, so an upgrade that changes it
//! fails here rather than mistyping a value.
//!
//! Expansion typing reads the type a schema declares at a value from the validation errors
//! reported there, including those inside the alternatives of a failed `anyOf` or `oneOf`.

use jsonschema::JsonType;
use jsonschema::error::TypeKind;
use jsonschema::error::ValidationErrorKind;
use serde_json::json;

#[test]
fn a_type_error_names_the_declared_types_at_the_value() {
    let validator = jsonschema::validator_for(&json!({"properties": {
        "single": {"type": "integer"},
        "nullable": {"type": ["integer", "null"]}
    }}))
    .expect("valid schema");
    let instance = json!({"single": "text", "nullable": "text"});
    let mut kinds: Vec<(String, Vec<JsonType>)> = validator
        .iter_errors(&instance)
        .map(|error| {
            let ValidationErrorKind::Type { kind } = error.kind() else {
                panic!("expected a type error, got {:?}", error.kind());
            };
            let mut types: Vec<JsonType> = match kind {
                TypeKind::Single(expected) => vec![*expected],
                TypeKind::Multiple(expected) => expected.iter().collect(),
            };
            types.sort_by_key(ToString::to_string);
            (error.instance_path().as_str().to_owned(), types)
        })
        .collect();
    kinds.sort_by(|left, right| left.0.cmp(&right.0));
    assert_eq!(
        kinds,
        [
            (
                "/nullable".to_owned(),
                vec![JsonType::Integer, JsonType::Null]
            ),
            ("/single".to_owned(), vec![JsonType::Integer]),
        ]
    );
}

#[test]
fn a_failed_any_of_keeps_each_alternative_s_errors_at_the_value() {
    let validator = jsonschema::validator_for(&json!({"properties": {
        "value": {"anyOf": [{"type": "integer"}, {"type": "null"}]}
    }}))
    .expect("valid schema");
    let instance = json!({"value": "text"});
    let errors: Vec<_> = validator.iter_errors(&instance).collect();
    let [error] = errors.as_slice() else {
        panic!("expected one error, got {errors:?}");
    };
    assert_eq!(error.instance_path().as_str(), "/value");
    let ValidationErrorKind::AnyOf { context } = error.kind() else {
        panic!("expected an anyOf error, got {:?}", error.kind());
    };
    let alternatives: Vec<Vec<(String, String)>> = context
        .iter()
        .map(|alternative| {
            alternative
                .iter()
                .map(|error| {
                    (
                        error.instance_path().as_str().to_owned(),
                        format!("{:?}", error.kind()),
                    )
                })
                .collect()
        })
        .collect();
    assert_eq!(
        alternatives,
        [
            vec![(
                "/value".to_owned(),
                "Type { kind: Single(Integer) }".to_owned()
            )],
            vec![(
                "/value".to_owned(),
                "Type { kind: Single(Null) }".to_owned()
            )],
        ]
    );
}

#[test]
fn a_failed_any_of_keeps_errors_below_the_value_in_each_alternative() {
    let validator = jsonschema::validator_for(&json!({"properties": {
        "section": {"anyOf": [
            {"properties": {"first": {"type": "string"}, "second": {"type": "integer"}}},
            {"type": "null"}
        ]}
    }}))
    .expect("valid schema");
    let instance = json!({"section": {"first": 1, "second": "text"}});
    let errors: Vec<_> = validator.iter_errors(&instance).collect();
    let [error] = errors.as_slice() else {
        panic!("expected one error, got {errors:?}");
    };
    assert_eq!(error.instance_path().as_str(), "/section");
    let ValidationErrorKind::AnyOf { context } = error.kind() else {
        panic!("expected an anyOf error, got {:?}", error.kind());
    };
    let mut first_alternative: Vec<(String, String)> = context[0]
        .iter()
        .map(|error| {
            (
                error.instance_path().as_str().to_owned(),
                format!("{:?}", error.kind()),
            )
        })
        .collect();
    first_alternative.sort();
    assert_eq!(
        first_alternative,
        [
            (
                "/section/first".to_owned(),
                "Type { kind: Single(String) }".to_owned()
            ),
            (
                "/section/second".to_owned(),
                "Type { kind: Single(Integer) }".to_owned()
            ),
        ]
    );
}

#[test]
fn a_repeated_schema_reports_a_separate_error_per_location_with_its_own_context() {
    let validator = jsonschema::validator_for(&json!({"items": {"oneOf": [
        {"properties": {"kind": {"const": "text"}, "value": {"type": "string"}}},
        {"properties": {"kind": {"const": "number"}, "value": {"type": "integer"}}}
    ]}}))
    .expect("valid schema");
    let instance = json!([{"kind": "text", "value": 1}, {"kind": "number", "value": "x"}]);
    let located: Vec<(String, String, Vec<Vec<String>>)> = validator
        .iter_errors(&instance)
        .map(|error| {
            let ValidationErrorKind::OneOfNotValid { context } = error.kind() else {
                panic!("expected a oneOf error, got {:?}", error.kind());
            };
            let alternatives = context
                .iter()
                .map(|alternative| {
                    let mut locations: Vec<String> = alternative
                        .iter()
                        .map(|error| error.instance_path().as_str().to_owned())
                        .collect();
                    locations.sort();
                    locations
                })
                .collect();
            (
                error.instance_path().as_str().to_owned(),
                error.evaluation_path().as_str().to_owned(),
                alternatives,
            )
        })
        .collect();
    assert_eq!(
        located,
        [
            (
                "/0".to_owned(),
                "/items/oneOf".to_owned(),
                vec![vec!["/0/value".to_owned()], vec!["/0/kind".to_owned()]],
            ),
            (
                "/1".to_owned(),
                "/items/oneOf".to_owned(),
                vec![vec!["/1/kind".to_owned()], vec!["/1/value".to_owned()]],
            ),
        ]
    );
}

#[test]
fn a_rejected_variant_reports_its_constant_and_forbidden_properties_where_they_are() {
    let validator = jsonschema::validator_for(&json!({"oneOf": [
        {"properties": {"kind": {"const": "text"}, "note": {"type": "string"}},
         "additionalProperties": false},
        {"properties": {"kind": {"enum": ["number"]}, "count": {"type": "integer"}},
         "additionalProperties": false}
    ]}))
    .expect("valid schema");
    let instance = json!({"kind": "text", "count": "42"});
    let errors: Vec<_> = validator.iter_errors(&instance).collect();
    let [error] = errors.as_slice() else {
        panic!("expected one error, got {errors:?}");
    };
    let ValidationErrorKind::OneOfNotValid { context } = error.kind() else {
        panic!("expected a oneOf error, got {:?}", error.kind());
    };
    let described: Vec<Vec<(String, String)>> = context
        .iter()
        .map(|alternative| {
            let mut errors: Vec<(String, String)> = alternative
                .iter()
                .map(|error| {
                    let kind = match error.kind() {
                        ValidationErrorKind::AdditionalProperties { unexpected } => {
                            format!("additionalProperties {unexpected:?}")
                        }
                        ValidationErrorKind::Constant { .. } => "const".to_owned(),
                        ValidationErrorKind::Enum { .. } => "enum".to_owned(),
                        ValidationErrorKind::Type { .. } => "type".to_owned(),
                        other => format!("{other:?}"),
                    };
                    (error.instance_path().as_str().to_owned(), kind)
                })
                .collect();
            errors.sort();
            errors
        })
        .collect();
    assert_eq!(
        described,
        [
            vec![("".to_owned(), "additionalProperties [\"count\"]".to_owned())],
            vec![
                ("/count".to_owned(), "type".to_owned()),
                ("/kind".to_owned(), "enum".to_owned()),
            ],
        ]
    );
}
