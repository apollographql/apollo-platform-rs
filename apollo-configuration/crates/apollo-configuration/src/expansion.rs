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
    /// file that exists but could not be read. The message is shown to the user; it must not
    /// contain credentials or expanded values.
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
///
/// ```
/// use apollo_configuration::{configuration, ParseYamlOptions};
/// use apollo_configuration::expansion::{argument_for_kind, LookupError, VariableProvider};
///
/// struct Settings;
/// impl VariableProvider for Settings {
///     fn get(&self, reference: &str) -> Result<String, LookupError> {
///         match argument_for_kind(reference, "settings")? {
///             "LIMIT" => Ok("8".into()),
///             _ => Err(LookupError::NotPresent),
///         }
///     }
/// }
///
/// #[configuration]
/// struct Config { limit: u32 }
/// let config: Config = ParseYamlOptions::default()
///     .add_variables(Settings)
///     .parse("limit: ${settings.LIMIT}")?;
/// assert_eq!(config.limit, 8);
/// # Ok::<(), apollo_configuration::ConfigError>(())
/// ```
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
/// Relative paths resolve against the process working directory.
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
        let mut text = String::from_utf8(bytes).map_err(|_| LookupError::NotUnicode)?;
        if text.ends_with('\n') {
            text.pop();
            if text.ends_with('\r') {
                text.pop();
            }
        }
        Ok(text)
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
        ExpandErrorKind::UnprefixedExpansion { .. }
        | ExpandErrorKind::NotUnicode { .. }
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
    if !variable.contains('.') {
        return Err(ExpandErrorKind::UnprefixedExpansion { span });
    }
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
    Err(ExpandErrorKind::InvalidExpansion { span })
}

fn expand_inner<'a>(
    value: &'a mut serde_json::Value,
    providers: &[Box<dyn VariableProvider>],
    location_data: &YamlLocationData,
    resolver: &crate::schema_ref::Resolver<'_>,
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
                    resolver,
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
                    resolver,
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
            // shellexpand applies fallbacks to any lookup error. Preserve non-missing failures
            // separately so that a fallback cannot suppress them.
            let mut lookup_failure = None;
            let expanded = shellexpand::env_with_context(original.as_str(), |name| {
                if lookup_failure.is_some() {
                    return Ok(None);
                }
                match expand_variable(name, span, providers) {
                    Ok(value) => Ok(Some(value)),
                    Err(error @ ExpandErrorKind::NotPresent { .. }) => Err(error),
                    Err(error) => {
                        lookup_failure = Some(error);
                        Ok(None)
                    }
                }
            });
            let result = match (lookup_failure, expanded) {
                (Some(error), _) => Err(error),
                (None, Ok(Cow::Borrowed(_))) => return,
                (None, Ok(Cow::Owned(expanded))) => {
                    coercion::coerce(original, expanded, resolver, path, span)
                }
                (None, Err(error)) => Err(error.cause),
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
    registry: &referencing::Registry,
    draft: jsonschema::Draft,
    injected: &crate::provenance::ProvenanceMap,
) -> Result<(), ExpandError> {
    let no_yaml = YamlLocationData::empty();
    let mut errors = vec![];
    let resolver = crate::schema_ref::root_resolver(registry, draft);
    expand_inner(
        value,
        providers,
        location_data.unwrap_or(&no_yaml),
        &resolver,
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
    use super::ExpandError;
    use super::LookupError;
    use super::MapVariables;
    use super::VariableProvider;
    use super::YamlLocationData;
    use crate::provenance::ProvenanceMap;
    use miette::EyreContext as _;
    use serde_json::json;
    use std::collections::HashMap;

    /// Expands against a registry built from `schema`, detecting the draft when none is given.
    pub(super) fn expand(
        value: &mut serde_json::Value,
        providers: &[Box<dyn VariableProvider>],
        location_data: Option<&YamlLocationData>,
        schema: &serde_json::Value,
        draft: Option<jsonschema::Draft>,
        injected: &ProvenanceMap,
    ) -> Result<(), ExpandError> {
        let draft = draft.unwrap_or_else(|| jsonschema::Draft::default().detect(schema));
        let registry = crate::schema_ref::build_registry(schema, draft).expect("valid test schema");
        super::expand(value, providers, location_data, &registry, draft, injected)
    }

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
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
        assert_eq!(json.as_str(), Some("value"));
    }

    #[test]
    fn expand_env_variable_inside_string() {
        let mut json = json!("this will be ${env.REPLACE}");
        let vars: Vec<Box<dyn VariableProvider>> = vec![Box::new(MapVariables(HashMap::from([(
            "REPLACE".to_string(),
            "value".to_string(),
        )])))];
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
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
            None,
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
            None,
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
            None,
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
            None,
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
        let err = expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections())
            .expect_err("should fail");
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
            None,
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
           ·                          ╰── include a configured kind prefix
         3 │           - works: ${env.REPLACE}
           ╰────
          help: use `${kind.NAME}` with a configured provider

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
            None,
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
            super::ExpandErrorKind::UnprefixedExpansion { span: span() },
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
            None,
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

    // Use a stable display path so snapshots do not depend on temporary-directory names.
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
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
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
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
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
            None,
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
            None,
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

        // Reading a directory fails even when the test runs with elevated permissions.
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
            None,
            &no_injections(),
        )
        .expect_err("should fail");
        assert!(matches!(
            err.errors.as_slice(),
            [super::ExpandErrorKind::Unreadable { .. }]
        ));
        // Normalize OS-specific error wording in the snapshot.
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
        use super::FileVariables;
        use std::io::Write as _;

        let mut file = tempfile::NamedTempFile::new().expect("can create temp file");
        file.write_all(b"from-file").expect("can write temp file");
        let mut json = json!({
            "from_env": "${env.VALUE}",
            "from_file": format!("${{file.{}}}", file.path().display()),
        });
        let vars: Vec<Box<dyn VariableProvider>> = vec![
            Box::new(MapVariables(HashMap::from([(
                "VALUE".into(),
                "from-map".into(),
            )]))),
            Box::new(FileVariables),
        ];
        expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections()).expect("should succeed");
        assert_eq!(json["from_env"], json!("from-map"));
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
        let err = expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections())
            .expect_err("should fail");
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
        let err = expand(&mut json, &vars, None, &NO_SCHEMA, None, &no_injections())
            .expect_err("should fail");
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
