//! Traits and types to customize `${}` expansion functionality.

mod coercion;

use crate::YamlLocationData;
use crate::errors::ExpandError;
use crate::errors::ExpandErrorKind;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use miette::SourceSpan;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

/// A provider lookup failure. Only [`UnrecognizedKind`](Self::UnrecognizedKind)
/// tries the next configured provider.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum LookupError {
    /// This provider does not own the reference's kind, such as `file.` given to a provider that
    /// only handles `env.`.
    UnrecognizedKind,
    /// The reference's kind was recognized, but nothing is available under that name — an unset
    /// environment variable, or a file that does not exist.
    NotPresent,
    /// The resolved value is not valid UTF-8.
    NotUnicode,
    /// The value could not be resolved for a reason not covered by the other variants, such as a
    /// file that exists but could not be read. The message is suitable for showing to the user.
    Other(String),
}

/// Return the argument after `kind.`, or [`LookupError::UnrecognizedKind`] for another prefix.
pub fn argument_for_kind<'a>(reference: &'a str, kind: &str) -> Result<&'a str, LookupError> {
    reference
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix('.'))
        .ok_or(LookupError::UnrecognizedKind)
}

/// Trait for resolving a `${...}` expansion reference, such as `env.VAR_NAME` or
/// `file./run/secrets/my_secret`.
pub trait VariableProvider {
    /// Resolve a reference including its kind prefix, excluding the `:-fallback` suffix.
    ///
    /// Return [`LookupError::UnrecognizedKind`] to try the next provider. Other errors
    /// stop lookup; `NotPresent` uses the reference's fallback when supplied.
    fn get(&self, reference: &str) -> Result<String, LookupError>;
}

/// A variable provider that returns values from environment variables using [`std::env::var`],
/// for `${env.VAR_NAME}` references.
#[derive(Debug, Clone, Default)]
pub struct EnvVariables;
impl VariableProvider for EnvVariables {
    fn get(&self, reference: &str) -> Result<String, LookupError> {
        let name = argument_for_kind(reference, "env")?;
        std::env::var(name).map_err(|err| match err {
            std::env::VarError::NotPresent => LookupError::NotPresent,
            std::env::VarError::NotUnicode(_) => LookupError::NotUnicode,
        })
    }
}

/// Read UTF-8 files for `${file.PATH}` references, removing one trailing LF or CRLF.
///
/// Enable with `.add_variables(FileVariables)`. Default options perform no expansion.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileVariables;
impl VariableProvider for FileVariables {
    fn get(&self, reference: &str) -> Result<String, LookupError> {
        let path = argument_for_kind(reference, "file")?;
        let bytes = std::fs::read(path).map_err(|err| match err.kind() {
            std::io::ErrorKind::NotFound => LookupError::NotPresent,
            _ => LookupError::Other(err.to_string()),
        })?;
        let text = String::from_utf8(bytes).map_err(|_| LookupError::NotUnicode)?;
        let trimmed = text
            .strip_suffix('\n')
            .map(|rest| rest.strip_suffix('\r').unwrap_or(rest))
            .unwrap_or(&text);
        Ok(trimmed.to_string())
    }
}

/// A variable provider that returns values from a fixed map of data, for example for mocking.
///
/// Recognizes the same `env.` prefix as [`EnvVariables`], stripping it before looking the
/// remaining name up in the map, so it can stand in for [`EnvVariables`] in tests.
#[derive(Debug, Clone, Default)]
pub struct MapVariables(pub HashMap<String, String>);
impl VariableProvider for MapVariables {
    fn get(&self, reference: &str) -> Result<String, LookupError> {
        let name = argument_for_kind(reference, "env")?;
        self.0.get(name).cloned().ok_or(LookupError::NotPresent)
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
            detail: format!("the expansion reference `{name}` is not present"),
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
        ExpandErrorKind::Unreadable { .. } => ExpandErrorKind::InjectedUnreadable {
            detail: detail(),
            provenance,
        },
        ExpandErrorKind::InjectedNotPresent { .. }
        | ExpandErrorKind::InjectedInvalid { .. }
        | ExpandErrorKind::InjectedUnreadable { .. } => cause,
    }
}

fn expand_variable(
    variable: &str,
    span: SourceSpan,
    providers: &[Box<dyn VariableProvider>],
) -> Result<String, ExpandErrorKind> {
    // A reference with no `.` at all can't name a kind, whatever the providers recognize — this
    // is a syntax check on what the user wrote, not a decision about which kind matches.
    if !variable.contains('.') {
        return Err(ExpandErrorKind::UnprefixedExpansion {
            span,
            name: variable.to_string(),
        });
    }
    // Providers run in the order they were added; the first to recognize the reference's kind
    // decides the outcome. One that doesn't recognize the kind is skipped rather than treated as
    // a failure, so a later provider still gets a chance at it.
    for provider in providers {
        match provider.get(variable) {
            Err(LookupError::UnrecognizedKind) => continue,
            Ok(value) => return Ok(value),
            Err(LookupError::NotPresent) => {
                return Err(ExpandErrorKind::NotPresent {
                    span,
                    name: variable.to_string(),
                });
            }
            Err(LookupError::NotUnicode) => return Err(ExpandErrorKind::NotUnicode { span }),
            Err(LookupError::Other(message)) => {
                return Err(ExpandErrorKind::Unreadable { span, message });
            }
        }
    }
    // No provider recognized the reference's kind at all, including when there were no providers
    // to ask.
    Err(ExpandErrorKind::InvalidExpansion { span })
}

fn expand_inner<'a>(
    value: &'a mut serde_json::Value,
    providers: &[Box<dyn VariableProvider>],
    location_data: &YamlLocationData,
    schema: &serde_json::Value,
    injected: &crate::provenance::ProvenanceMap,
    path: &mut Vec<LocationSegment<'a>>,
    errors: &mut Vec<ExpandErrorKind>,
) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, value) in map.iter_mut() {
                path.push(LocationSegment::Property(key.as_str().into()));
                expand_inner(
                    value,
                    providers,
                    location_data,
                    schema,
                    injected,
                    path,
                    errors,
                );
                path.pop();
            }
        }
        serde_json::Value::Array(vec) => {
            for (key, value) in vec.iter_mut().enumerate() {
                path.push(LocationSegment::Index(key));
                expand_inner(
                    value,
                    providers,
                    location_data,
                    schema,
                    injected,
                    path,
                    errors,
                );
                path.pop();
            }
        }
        serde_json::Value::String(original) => {
            let location: Location = path.iter().cloned().collect();
            let span = location_data
                .resolve_instance_span(&location)
                .unwrap_or_else(|| SourceSpan::new(0.into(), 0));
            let result = match shellexpand::env_with_context(original.as_str(), |name| {
                expand_variable(name, span, providers).map(Some)
            }) {
                Ok(Cow::Borrowed(_)) => return,
                Ok(Cow::Owned(expanded)) => {
                    coercion::coerce(original, expanded, schema, path, span)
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
    providers: &[Box<dyn VariableProvider>],
    location_data: Option<&YamlLocationData>,
    schema: &serde_json::Value,
    injected: &crate::provenance::ProvenanceMap,
) -> Result<(), ExpandError> {
    let no_yaml = YamlLocationData::empty();
    let mut errors = vec![];
    expand_inner(
        value,
        providers,
        location_data.unwrap_or(&no_yaml),
        schema,
        injected,
        &mut Vec::new(),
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
    use super::LookupError;
    use super::MapVariables;
    use super::VariableProvider;
    use super::expand;
    use crate::provenance::ProvenanceMap;
    use miette::EyreContext as _;
    use serde_json::json;
    use std::collections::HashMap;

    fn no_injections() -> ProvenanceMap {
        ProvenanceMap::default()
    }

    fn providers(provider: impl VariableProvider + 'static) -> Vec<Box<dyn VariableProvider>> {
        vec![Box::new(provider)]
    }
    const NO_SCHEMA: serde_json::Value = serde_json::Value::Bool(true);

    #[test]
    fn expand_env_variable() {
        let mut json = json!("${env.REPLACE}");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json.as_str(), Some("value"));
    }

    #[test]
    fn expand_env_variable_inside_string() {
        let mut json = json!("this will be ${env.REPLACE}");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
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
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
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
        let err = expand(
            &mut json,
            &providers(vars),
            None,
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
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
        expand(
            &mut json,
            &providers(vars),
            None,
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect("should succeed");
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
        let err = expand(
            &mut json,
            &providers(vars),
            None,
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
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
        let err = expand(
            &mut json,
            &providers(vars),
            None,
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        println!("{:?}", miette::Report::new(err));
    }

    #[test]
    fn collects_all_errors() {
        let mut json = json!([
            "$REPLACE ${other.REPLACE}",
            { "works": "${env.REPLACE}" },
            { "nested": "${env.DOESNOTEXIST}" },
        ]);
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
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
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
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

        Error: apollo::configuration::expansion_invalid

          × invalid bare expansion
           ╭─[2:13]
         1 │ 
         2 │           - '$REPLACE ${other.REPLACE}'
           ·             ─────────────┬─────────────
           ·                          ╰── change this to `${env.REPLACE}`
         3 │           - works: ${env.REPLACE}
           ╰────

        Error: apollo::configuration::expansion_missing

          × expansion value not present
           ╭─[4:23]
         3 │           - works: ${env.REPLACE}
         4 │           - { nested: "${env.DOESNOTEXIST}" }
           ·                       ───────────┬──────────
           ·                                  ╰── expansion value not present
         5 │         
           ╰────
        "#);
    }

    #[test]
    fn not_unicode() {
        // Like `MapVariables`, but with non-utf8 strings allowed
        struct MockNonUtf8Variables;
        impl VariableProvider for MockNonUtf8Variables {
            fn get(&self, reference: &str) -> Result<String, LookupError> {
                let name = super::argument_for_kind(reference, "env")?;
                match name {
                    "NON_UTF8" => Err(LookupError::NotUnicode),
                    _ => Ok(name.to_lowercase()),
                }
            }
        }

        let mut json = json!({
            "UTF8": "${env.UTF8}",
            "NON_UTF8": "${env.NON_UTF8}",
        });
        let vars = MockNonUtf8Variables;
        let err = expand(
            &mut json,
            &providers(vars),
            None,
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotUnicode { .. }]
        ));
    }

    #[test]
    fn every_expansion_code_is_in_the_expansion_family() {
        use miette::Diagnostic as _;

        let span = || miette::SourceSpan::new(0.into(), 0);
        let every_kind = [
            super::ExpandErrorKind::NotPresent {
                span: span(),
                name: "MISSING".to_string(),
            },
            super::ExpandErrorKind::InvalidExpansion { span: span() },
            super::ExpandErrorKind::NotUnicode { span: span() },
            super::ExpandErrorKind::Unreadable {
                span: span(),
                message: String::new(),
            },
            super::ExpandErrorKind::UnprefixedExpansion {
                span: span(),
                name: String::new(),
            },
            super::ExpandErrorKind::NotANumber {
                span: span(),
                declared: "an integer",
            },
            super::ExpandErrorKind::NotABoolean { span: span() },
            super::ExpandErrorKind::InjectedNotPresent {
                detail: String::new(),
                provenance: String::new(),
            },
            super::ExpandErrorKind::InjectedInvalid {
                detail: String::new(),
                provenance: String::new(),
            },
            super::ExpandErrorKind::InjectedUnreadable {
                detail: String::new(),
                provenance: String::new(),
            },
        ];

        for kind in every_kind {
            let code = kind
                .code()
                .map(|code| code.to_string())
                .expect("every expansion failure carries a code");
            assert!(
                code.starts_with("apollo::configuration::expansion"),
                "{code} is outside the expansion code family"
            );
        }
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
            Some("apollo::configuration::expansion_missing".to_string())
        );
        assert_eq!(
            code(super::ExpandErrorKind::NotUnicode {
                span: (0, 0).into()
            }),
            Some("apollo::configuration::expansion_invalid".to_string())
        );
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
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "ENABLED".to_string(),
            "s3cr3t".to_string(),
        )])))];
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

        Error: apollo::configuration::expansion_not_a_boolean

          × expanded value is not a boolean
           ╭────
         1 │ enabled: ${env.ENABLED}
           ·          ───────┬──────
           ·                 ╰── this value does not parse as a boolean
           ╰────
          help: the schema declares this field as a boolean; use `true` or `false`
        "#);
    }

    fn file_expansion_document(path: &std::path::Path) -> (serde_json::Value, String) {
        let source_code = format!("secret: ${{file.{}}}\n", path.display());
        let json = json!({ "secret": format!("${{file.{}}}", path.display()) });
        (json, source_code)
    }

    /// Like [`file_expansion_document`], but the YAML source shown in a rendered diagnostic
    /// names `display_path` while the value actually looked up is `real_path`.
    ///
    /// [`crate::YamlLocationData`] locates a diagnostic's span by walking the JSON structure
    /// (matching keys and indices), not by matching the field's text against the source, so the
    /// two paths can differ freely. That split keeps a snapshotted diagnostic's rendered width
    /// stable across machines even though a real temp file's path is not.
    fn file_expansion_document_with_display_path(
        display_path: &str,
        real_path: &std::path::Path,
    ) -> (serde_json::Value, String) {
        let source_code = format!("secret: ${{file.{display_path}}}\n");
        let json = json!({ "secret": format!("${{file.{}}}", real_path.display()) });
        (json, source_code)
    }

    #[test]
    fn file_expansion_reads_the_file() {
        use super::FileVariables;
        use std::io::Write as _;

        let mut file = tempfile::NamedTempFile::new().expect("can create temp file");
        file.write_all(b"the-secret-value")
            .expect("can write temp file");
        let mut json = json!({ "secret": format!("${{file.{}}}", file.path().display()) });
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(FileVariables)];
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json["secret"], json!("the-secret-value"));
    }

    #[test]
    fn file_expansion_strips_one_trailing_newline() {
        use super::FileVariables;
        use std::io::Write as _;

        let mut file = tempfile::NamedTempFile::new().expect("can create temp file");
        file.write_all(b"the-secret-value\n")
            .expect("can write temp file");
        let mut json = json!({ "secret": format!("${{file.{}}}", file.path().display()) });
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(FileVariables)];
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json["secret"], json!("the-secret-value"));
    }

    #[test]
    fn file_expansion_missing_file_is_not_present() {
        use super::FileVariables;

        let path = std::path::Path::new("/nonexistent/apollo-configuration-test-path");
        let (mut json, source_code) = file_expansion_document(path);
        let marked_yaml = crate::YamlLocationData::parse(&source_code).expect("valid yaml");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(FileVariables)];
        let err = expand(
            &mut json,
            &vars,
            Some(&marked_yaml),
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotPresent { .. }]
        ));
        insta::assert_snapshot!(print_miette(&err), @r#"
        apollo::configuration::expansion

          × could not expand configuration values

        Error: apollo::configuration::expansion_missing

          × expansion value not present
           ╭────
         1 │ secret: ${file./nonexistent/apollo-configuration-test-path}
           ·         ─────────────────────────┬─────────────────────────
           ·                                  ╰── expansion value not present
           ╰────
        "#);
    }

    #[test]
    fn file_expansion_non_utf8_contents_is_a_clear_diagnostic() {
        use super::FileVariables;
        use std::io::Write as _;

        let mut file = tempfile::NamedTempFile::new().expect("can create temp file");
        file.write_all(&[0xff, 0xfe, 0xfd])
            .expect("can write temp file");
        let (mut json, source_code) =
            file_expansion_document_with_display_path("/secret/file", file.path());
        let marked_yaml = crate::YamlLocationData::parse(&source_code).expect("valid yaml");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(FileVariables)];
        let err = expand(
            &mut json,
            &vars,
            Some(&marked_yaml),
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotUnicode { .. }]
        ));
        insta::assert_snapshot!(print_miette(&err), @r#"
        apollo::configuration::expansion

          × could not expand configuration values

        Error: apollo::configuration::expansion_invalid

          × expanded value contains invalid characters
           ╭────
         1 │ secret: ${file./secret/file}
           ·         ──────────┬─────────
           ·                   ╰── could not expand this value
           ╰────
          help: expanded values must be valid UTF-8
        "#);
    }

    #[test]
    fn file_expansion_unreadable_path_is_a_clear_diagnostic() {
        use super::FileVariables;

        // A directory is not `NotFound`, but `std::fs::read` still can't produce a string from
        // it — a portable stand-in for "exists but unreadable" that doesn't depend on
        // permissions, which behave differently across platforms and CI users.
        let dir = tempfile::tempdir().expect("can create temp dir");
        let (mut json, source_code) =
            file_expansion_document_with_display_path("/secret/dir", dir.path());
        let marked_yaml = crate::YamlLocationData::parse(&source_code).expect("valid yaml");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(FileVariables)];
        let err = expand(
            &mut json,
            &vars,
            Some(&marked_yaml),
            &NO_SCHEMA,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::Unreadable { .. }]
        ));
        // The io error message after "help:" is the OS's own wording for "this is a directory",
        // which is not the same string on every platform, so it is redacted before the
        // diagnostic text is pinned in the snapshot below.
        let rendered = print_miette(&err)
            .lines()
            .map(|line| {
                if line.trim_start().starts_with("help:") {
                    "    help: <PLATFORM_SPECIFIC_IO_ERROR>".to_string()
                } else {
                    line.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        insta::assert_snapshot!(rendered, @r#"
        apollo::configuration::expansion

          × could not expand configuration values

        Error: apollo::configuration::expansion_unreadable

          × could not resolve expansion
           ╭────
         1 │ secret: ${file./secret/dir}
           ·         ─────────┬─────────
           ·                  ╰── could not resolve this value
           ╰────
            help: <PLATFORM_SPECIFIC_IO_ERROR>
        "#);
    }

    #[test]
    fn multiple_providers_resolve_each_others_kinds() {
        use super::EnvVariables;
        use super::FileVariables;
        use std::io::Write as _;

        let mut file = tempfile::NamedTempFile::new().expect("can create temp file");
        file.write_all(b"from-file").expect("can write temp file");
        let mut json = json!({
            "from_env": "${env.CARGO_PKG_NAME}",
            "from_file": format!("${{file.{}}}", file.path().display()),
        });
        let vars: Vec<Box<dyn VariableProvider>> =
            vec![Box::new(EnvVariables), Box::new(FileVariables)];
        expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect("should succeed");
        assert_eq!(json["from_env"], json!(env!("CARGO_PKG_NAME")));
        assert_eq!(json["from_file"], json!("from-file"));
    }

    #[test]
    fn a_later_provider_does_not_run_when_an_earlier_one_recognizes_the_kind() {
        // A recognized kind stops lookup even when its value is missing.
        let fallback = MapVariables(HashMap::from([(
            "APOLLO_CONFIGURATION_TEST_DOES_NOT_EXIST".to_string(),
            "should-not-be-used".to_string(),
        )]));
        let mut json = json!({ "value": "${env.APOLLO_CONFIGURATION_TEST_DOES_NOT_EXIST}" });
        let vars: Vec<Box<dyn VariableProvider>> =
            vec![Box::new(MapVariables(HashMap::new())), Box::new(fallback)];
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::NotPresent { .. }]
        ));
    }

    #[test]
    fn unrecognized_kind_with_no_matching_provider_is_a_clear_diagnostic() {
        use super::EnvVariables;
        use super::FileVariables;

        let mut json = json!({ "value": "${other.REPLACE}" });
        let vars: Vec<Box<dyn VariableProvider>> =
            vec![Box::new(EnvVariables), Box::new(FileVariables)];
        let err =
            expand(&mut json, &vars, None, &NO_SCHEMA, &no_injections()).expect_err("should fail");
        let report = print_miette(&err);
        assert!(
            report.contains("no configured provider recognizes this expansion kind"),
            "{report}"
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
