//! Traits and types to customize `${}` expansion functionality.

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

/// Re-express an expansion failure as one attributed to the injection that supplied the value.
///
/// The failure keeps the code its document-sourced counterpart carries, so a consumer matching on
/// codes sees the same failure whichever way the value arrived. Each kind's own help is folded
/// into the message, because the help slot carries the provenance instead -- which source set the
/// value is the more useful hint when the value is not in the document at all.
fn injected_expansion_error(
    cause: ExpandErrorKind,
    source: &crate::provenance::Provenance,
) -> ExpandErrorKind {
    let provenance = source.to_string();
    match cause {
        // The name is the argument of an `env.` reference, so it names a variable rather than
        // repeating any of the value -- and it is the only thing that says what to set, where a
        // document-sourced failure has the span to show it.
        ExpandErrorKind::NotPresent { name, .. } => ExpandErrorKind::InjectedNotPresent {
            detail: format!("the environment variable `{name}` is not present"),
            provenance,
        },
        ExpandErrorKind::NotUnicode { .. } => ExpandErrorKind::InjectedInvalid {
            detail: "expanded value contains invalid characters; environment variables must \
                     contain UTF-8 values to be used in configuration"
                .to_string(),
            provenance,
        },
        ExpandErrorKind::InvalidExpansion { .. } => ExpandErrorKind::InjectedInvalid {
            detail: "invalid expansion kind; only `env.` expansions are supported".to_string(),
            provenance,
        },
        // Unlike the `env.` cases above, the text of a bare expansion parsed as nothing in
        // particular: it is a slice of the injected value, and quoting it back would print a
        // value this crate otherwise withholds. Show the shape to write instead.
        ExpandErrorKind::UnprefixedExpansion { .. } => ExpandErrorKind::InjectedInvalid {
            detail: "invalid bare expansion; write `${env.VARIABLE}`".to_string(),
            provenance,
        },
        // Expansion visits each value once, so a failure reaching here has not been attributed yet.
        already @ (ExpandErrorKind::InjectedNotPresent { .. }
        | ExpandErrorKind::InjectedInvalid { .. }) => already,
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
                    injected,
                    path.push(key.as_str()),
                    errors,
                );
            }
        }
        serde_json::Value::Array(vec) => {
            for (key, value) in vec.iter_mut().enumerate() {
                expand_inner(value, vars, location_data, injected, path.push(key), errors);
            }
        }
        serde_json::Value::String(string) => {
            let location = Location::from(&path);
            // XXX(@goto-bus-stop): ideally this would point to the actual variable, not the whole
            // string
            let span = location_data
                .resolve_instance_span(&location)
                .unwrap_or_else(|| SourceSpan::new(0.into(), 0));
            match shellexpand::env_with_context(string, |name| {
                // XXX(@goto-bus-stop): we could allow using variable expansion on numeric fields
                // if we used schema type information here
                expand_variable(name, span, vars).map(Some)
            }) {
                Ok(Cow::Borrowed(_)) => {
                    // Unchanged
                }
                Ok(Cow::Owned(expanded)) => {
                    *string = expanded;
                }
                Err(err) => {
                    // A failure inside a value an injection wrote has no document location worth
                    // labelling: the document's line at this path is the one the injection
                    // replaced, so labelling it blames the operator for a value they did not
                    // write. Name the injection instead.
                    match injected.lookup(&location.to_string()) {
                        Some(source) => errors.push(injected_expansion_error(err.cause, source)),
                        None => errors.push(err.cause),
                    }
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
    injected: &crate::provenance::ProvenanceMap,
) -> Result<(), ExpandError> {
    let no_yaml = YamlLocationData::empty();
    let mut errors = vec![];
    expand_inner(
        value,
        vars,
        location_data.unwrap_or(&no_yaml),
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

    /// These cases are about expansion itself, with nothing injected.
    fn no_injections() -> ProvenanceMap {
        ProvenanceMap::default()
    }

    #[test]
    fn expand_env_variable() {
        let mut json = json!("${env.REPLACE}");
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        expand(&mut json, &vars, None, &no_injections()).expect("should succeed");
        assert_eq!(json.as_str(), Some("value"));
    }

    #[test]
    fn expand_env_variable_inside_string() {
        let mut json = json!("this will be ${env.REPLACE}");
        let vars = MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )]));
        expand(&mut json, &vars, None, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &no_injections()).expect("should succeed");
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
        let err = expand(&mut json, &vars, None, &no_injections()).expect_err("should fail");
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
        expand(&mut json, &vars, None, &no_injections()).expect("should succeed");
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
        let err = expand(&mut json, &vars, None, &no_injections()).expect_err("should fail");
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
        let err = expand(&mut json, &vars, None, &no_injections()).expect_err("should fail");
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
        let err = expand(&mut json, &vars, None, &no_injections()).expect_err("should fail");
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
        let err = expand(&mut json, &vars, Some(&marked_yaml), &no_injections())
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
        let err = expand(&mut json, &vars, None, &no_injections()).expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotUnicode { .. }]
        ));
    }

    /// A failure inside an injected value keeps the code its document-sourced counterpart
    /// carries. Flattening every kind onto one code tells a consumer matching on codes that a
    /// variable it never set was malformed, when the variable is simply absent.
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
