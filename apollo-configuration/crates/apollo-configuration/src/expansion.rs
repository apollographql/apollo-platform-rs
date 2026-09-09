//! Traits and types to customize `${}` expansion functionality.

mod coercion;

use crate::YamlLocationData;
use crate::errors::ExpandError;
use crate::errors::ExpandErrorKind;
use jsonschema::paths::LazyLocation;
use jsonschema::paths::Location;
use miette::SourceSpan;
use std::borrow::Cow;
use std::collections::HashMap;
use std::env::VarError;
use std::sync::Arc;

/// Trait for resolving `${env.VAR_NAME}` style expansions.
pub trait VariableProvider {
    /// Return the value to substitute for a `${env.VAR_NAME}` style expansion.
    fn get<'a>(&'a self, name: &str) -> Result<Cow<'a, str>, VarError>;
}

impl VariableProvider for () {
    fn get<'a>(&'a self, _name: &str) -> Result<Cow<'a, str>, VarError> {
        Err(VarError::NotPresent)
    }
}

/// A variable provider that returns values from environment variables using [`std::env::var`].
#[derive(Debug, Clone, Default)]
pub struct EnvVariables;
impl VariableProvider for EnvVariables {
    fn get<'a>(&'a self, name: &str) -> Result<Cow<'a, str>, VarError> {
        std::env::var(name).map(Cow::Owned)
    }
}

/// A variable provider that returns values from a fixed map of data, for example for mocking.
#[derive(Debug, Clone, Default)]
pub struct MapVariables(pub HashMap<String, String>);
impl VariableProvider for MapVariables {
    fn get<'a>(&'a self, name: &str) -> Result<Cow<'a, str>, VarError> {
        self.0
            .get(name)
            .map(|value| Cow::Borrowed(value.as_str()))
            .ok_or(VarError::NotPresent)
    }
}

fn injected_expansion_error(
    cause: ExpandErrorKind,
    source: &crate::provenance::Provenance,
) -> ExpandErrorKind {
    use miette::Diagnostic as _;

    let provenance = source.to_string();
    let detail = || match cause.help() {
        Some(help) => format!("{cause}; {help}"),
        None => cause.to_string(),
    };
    match &cause {
        ExpandErrorKind::NotPresent { name, .. } => ExpandErrorKind::InjectedNotPresent {
            detail: format!("the environment variable `{name}` is not present"),
            provenance,
        },
        // A bare expansion may contain secret text. Show the expected syntax.
        ExpandErrorKind::UnprefixedExpansion { .. } => ExpandErrorKind::InjectedInvalid {
            detail: "invalid bare expansion; write `${env.VARIABLE}`".to_string(),
            provenance,
        },
        ExpandErrorKind::NotUnicode { .. }
        | ExpandErrorKind::InvalidExpansion { .. }
        | ExpandErrorKind::NotANumber { .. }
        | ExpandErrorKind::NotABoolean { .. } => ExpandErrorKind::InjectedInvalid {
            detail: detail(),
            provenance,
        },
        ExpandErrorKind::InjectedNotPresent { .. } | ExpandErrorKind::InjectedInvalid { .. } => {
            cause
        }
    }
}

fn expand_variable<'v>(
    variable: &str,
    span: SourceSpan,
    vars: &'v dyn VariableProvider,
) -> Result<Cow<'v, str>, ExpandErrorKind> {
    let Some((kind, argument)) = variable.split_once('.') else {
        return Err(ExpandErrorKind::UnprefixedExpansion {
            span,
            name: variable.to_string(),
        });
    };
    // XXX(@goto-bus-stop): We could instead give the whole value to the variable provider,
    // so users could add more than just `env.` (and `file.` which will probably be default in
    // future).
    match kind {
        "env" => match vars.get(argument) {
            Ok(value) => Ok(value),
            Err(VarError::NotPresent) => Err(ExpandErrorKind::NotPresent {
                span,
                name: argument.to_string(),
            }),
            Err(VarError::NotUnicode(_)) => Err(ExpandErrorKind::NotUnicode { span }),
        },
        _ => Err(ExpandErrorKind::InvalidExpansion { span }),
    }
}

fn expand_inner(
    value: &mut serde_json::Value,
    vars: &dyn VariableProvider,
    location_data: &YamlLocationData,
    schema: &serde_json::Value,
    injected: &crate::provenance::ProvenanceMap,
    path: LazyLocation,
    errors: &mut Vec<ExpandErrorKind>,
) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                expand_inner(
                    value,
                    vars,
                    location_data,
                    schema,
                    injected,
                    path.push(key.as_str()),
                    errors,
                );
            }
        }
        serde_json::Value::Array(vec) => {
            for (key, value) in vec.iter_mut().enumerate() {
                expand_inner(
                    value,
                    vars,
                    location_data,
                    schema,
                    injected,
                    path.push(key),
                    errors,
                );
            }
        }
        serde_json::Value::String(original) => {
            let location = Location::from(&path);
            let span = location_data
                .resolve_instance_span(&location)
                .unwrap_or_else(|| SourceSpan::new(0.into(), 0));
            let result = match shellexpand::env_with_context(original.as_str(), |name| {
                expand_variable(name, span, vars).map(Some)
            }) {
                Ok(Cow::Borrowed(_)) => return,
                Ok(Cow::Owned(expanded)) => {
                    coercion::coerce(original, expanded, schema, &location, span)
                }
                Err(error) => Err(error.cause),
            };
            match result {
                Ok(expanded) => *value = expanded,
                Err(cause) => {
                    let error = match injected.lookup(&location.to_string()) {
                        Some(source) => injected_expansion_error(cause, source),
                        None => cause,
                    };
                    errors.push(error);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn expand(
    value: &mut serde_json::Value,
    vars: &dyn VariableProvider,
    location_data: Option<&YamlLocationData>,
    schema: &serde_json::Value,
    injected: &crate::provenance::ProvenanceMap,
) -> Result<(), ExpandError> {
    let no_yaml = YamlLocationData::empty();
    let mut errors = vec![];
    expand_inner(
        value,
        vars,
        location_data.unwrap_or(&no_yaml),
        schema,
        injected,
        LazyLocation::new(),
        &mut errors,
    );

    if errors.is_empty() {
        Ok(())
    } else {
        Err(ExpandError {
            source_code: location_data
                .map(|data| data.source_code.clone())
                .unwrap_or_else(|| Arc::from("")),
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::MapVariables;
    use super::VariableProvider;
    use super::expand;
    use crate::provenance::ProvenanceMap;
    use miette::EyreContext as _;
    use serde_json::json;
    use std::collections::HashMap;
    use std::ffi::OsString;

    fn no_injections() -> ProvenanceMap {
        ProvenanceMap::default()
    }

    /// A schema that declares nothing about any field, for tests that don't exercise
    /// schema-directed coercion.
    static NO_SCHEMA: std::sync::LazyLock<serde_json::Value> =
        std::sync::LazyLock::new(|| json!({}));

    #[test]
    fn expand_env_variable() {
        let mut json = json!("${env.REPLACE}");
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json.as_str(), Some("value"));
    }

    #[test]
    fn expand_env_variable_inside_string() {
        let mut json = json!("this will be ${env.REPLACE}");
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json.as_str(), Some("this will be value"));
    }

    #[test]
    fn expand_env_variable_inside_nesting() {
        let mut json = json!({
            "object": {
                "array": ["${env.REPLACE}"],
            }
        });
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json["object"]["array"][0].as_str(), Some("value"));
    }

    #[test]
    fn missing_variable_error() {
        let mut json = json!({
            "object": {
                "array": ["${env.REPLACE}"],
            }
        });
        let vars = MapVariables(HashMap::new());
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        println!("{:?}", err);
    }

    #[test]
    fn missing_defaulted_variable() {
        let mut json = json!({
            "object": {
                "array": ["${env.REPLACE:-default}"],
            }
        });
        let vars = MapVariables(HashMap::new());
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json["object"]["array"][0].as_str(), Some("default"));
    }

    #[test]
    fn unprefixed_replacement() {
        let mut json = json!({
            "object": {
                "array": ["$REPLACE"],
            }
        });
        let vars = MapVariables(HashMap::new());
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        println!("{:?}", miette::Report::new(err));
    }

    #[test]
    fn unsupported_prefix() {
        let mut json = json!({
            "object": {
                "array": ["${other.REPLACE}"],
            }
        });
        let vars = MapVariables(HashMap::new());
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        println!("{:?}", miette::Report::new(err));
    }

    #[test]
    fn collects_all_errors() {
        let mut json = json!([
            "$REPLACE ${other.REPLACE}",
            { "works": "${env.REPLACE}" },
            { "nested": "${env.DOESNOTEXIST}" },
        ]);
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        println!("{:?}", miette::Report::new(err));
    }

    #[test]
    fn diagnostics() {
        let mut json = json!([
            "$REPLACE ${other.REPLACE}",
            { "works": "${env.REPLACE}" },
            { "nested": "${env.DOESNOTEXIST}" },
        ]);
        let source_code = r#"
          - '$REPLACE ${other.REPLACE}'
          - works: ${env.REPLACE}
          - { nested: "${env.DOESNOTEXIST}" }
        "#;
        let marked_yaml = crate::YamlLocationData::parse(source_code).expect("valid yaml");
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        let err = expand(
            &mut json,
            &vars,
            Some(&marked_yaml),
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        insta::assert_snapshot!(print_miette(&err), @r#"
        apollo::configuration::expansion

          × could not expand configuration values

        Error: apollo::configuration::env_invalid

          × invalid bare expansion
           ╭─[2:13]
         1 │ 
         2 │           - '$REPLACE ${other.REPLACE}'
           ·             ─────────────┬─────────────
           ·                          ╰── change this to `${env.REPLACE}`
         3 │           - works: ${env.REPLACE}
           ╰────

        Error: apollo::configuration::env_missing

          × environment variable not present
           ╭─[4:23]
         3 │           - works: ${env.REPLACE}
         4 │           - { nested: "${env.DOESNOTEXIST}" }
           ·                       ───────────┬──────────
           ·                                  ╰── environment variable not present
         5 │         
           ╰────
        "#);
    }

    #[test]
    fn not_unicode() {
        // Like `MapVariables`, but with non-utf8 strings allowed
        struct MockNonUtf8Variables;
        impl VariableProvider for MockNonUtf8Variables {
            fn get<'a>(
                &'a self,
                name: &str,
            ) -> Result<std::borrow::Cow<'a, str>, std::env::VarError> {
                match name {
                    "NON_UTF8" => Err(std::env::VarError::NotUnicode(OsString::new())),
                    _ => Ok(std::borrow::Cow::Owned(name.to_lowercase())),
                }
            }
        }

        let mut json = json!({
            "UTF8": "${env.UTF8}",
            "NON_UTF8": "${env.NON_UTF8}",
        });
        let vars = MockNonUtf8Variables;
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotUnicode { .. }]
        ));
    }

    #[test]
    fn an_injected_failure_keeps_the_code_of_the_failure_it_came_from() {
        use miette::Diagnostic as _;

        let source = crate::provenance::Provenance::Set {
            source: crate::provenance::InjectionSource::EnvVar {
                name: "APOLLO_ENDPOINT".to_string(),
            },
        };
        let code = |kind| {
            super::injected_expansion_error(kind, &source)
                .code()
                .map(|c| c.to_string())
        };

        assert_eq!(
            code(super::ExpandErrorKind::NotPresent {
                span: (0, 0).into(),
                name: "MISSING".to_string(),
            }),
            Some("apollo::configuration::env_missing".to_string())
        );
        assert_eq!(
            code(super::ExpandErrorKind::NotUnicode {
                span: (0, 0).into()
            }),
            Some("apollo::configuration::env_invalid".to_string())
        );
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        let err =
            expand(&mut json, &vars, None, &schema, &no_injections()).expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotANumber { .. }]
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        let err =
            expand(&mut json, &vars, None, &schema, &no_injections()).expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotANumber { .. }]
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
            let err =
                expand(&mut json, &vars, None, &schema, &no_injections()).expect_err("should fail");
            assert!(
                matches!(
                    err.errors.as_slice(),
                    [super::ExpandErrorKind::NotABoolean { .. }]
                ),
                "{spelling} should not parse as a boolean"
            );
            assert_eq!(json["enabled"], json!("${env.ENABLED}"));
        }
    }

    #[test]
    fn boolean_failure_diagnostic_names_the_span_not_the_value() {
        let mut json = json!({ "enabled": "${env.ENABLED}" });
        let schema = json!({
            "type": "object",
            "properties": { "enabled": { "type": "boolean" } },
        });
        let source_code = "enabled: ${env.ENABLED}\n";
        let marked_yaml = crate::YamlLocationData::parse(source_code).expect("valid yaml");
        let vars = MapVariables(HashMap::from([(
            "ENABLED".to_string(),
            "s3cr3t".to_string(),
        )]));
        let err = expand(
            &mut json,
            &vars,
            Some(&marked_yaml),
            &schema,
            &no_injections(),
        )
        .expect_err("should fail");
        let rendered = print_miette(&err);
        assert!(
            !rendered.contains("s3cr3t"),
            "the expanded value must stay out of the diagnostic: {rendered}"
        );
        insta::assert_snapshot!(rendered, @r#"
        apollo::configuration::expansion

          × could not expand configuration values

        Error: apollo::configuration::env_not_a_boolean

          × expanded value is not a boolean
           ╭────
         1 │ enabled: ${env.ENABLED}
           ·          ───────┬──────
           ·                 ╰── this value does not parse as a boolean
           ╰────
          help: the schema declares this field as a boolean; use `true` or `false`
        "#);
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
        assert_eq!(json["overrides"]["some_key"], json!(3));
    }

    #[test]
    fn an_all_digit_map_key_still_coerces() {
        // `Location` re-derives a segment's kind from its text, so `overrides.1` reaches the
        // schema walk as an array index rather than a property name.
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
        assert_eq!(json["overrides"]["1"], json!(3));
    }

    #[test]
    fn combinator_alternatives_that_agree_on_a_kind_coerce() {
        for combinator in ["anyOf", "oneOf"] {
            let mut json = json!({ "limit": "${env.LIMIT}" });
            let schema = json!({
                "type": "object",
                "properties": {
                    "limit": { combinator: [{ "type": "integer" }, { "type": "integer" }] },
                },
            });
            let vars = MapVariables(HashMap::from([("LIMIT".to_string(), "9".to_string())]));
            expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
            expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
        assert_eq!(json["limit"], json!("9"));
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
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
                "Loop": { "anyOf": [{ "$ref": "#/$defs/Loop" }] },
            },
        });
        let vars = MapVariables(HashMap::from([("COUNT".to_string(), "4".to_string())]));
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
        assert_eq!(json["outer"]["count"], json!("4"));
        assert_eq!(json["direct"], json!("4"));
    }

    #[test]
    fn a_default_containing_a_dollar_is_still_a_whole_expansion() {
        let mut json = json!({ "limit": "${env.LIMIT:-$$1}" });
        let schema = json!({
            "type": "object",
            "properties": { "limit": { "type": "integer" } },
        });
        let vars = MapVariables(HashMap::new());
        let err =
            expand(&mut json, &vars, None, &schema, &no_injections()).expect_err("should fail");
        // The default expands to `$1`, which is not an integer. Reaching the coercion at all is
        // the point: counting `$` characters would have classified this as partial expansion.
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotANumber { .. }]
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
        expand(&mut json, &vars, None, &schema, &no_injections()).expect("should succeed");
        assert_eq!(json["limit"], json!("9}"));
    }

    fn print_miette(diagnostic: &dyn miette::Diagnostic) -> String {
        struct F<'a>(&'a dyn miette::Diagnostic);
        impl std::fmt::Display for F<'_> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                miette::MietteHandlerOpts::new()
                    .color(false)
                    .build()
                    .debug(self.0, f)
            }
        }

        F(diagnostic).to_string()
    }
}
