//! Tracking where a configuration value came from, for values that never had a place in the YAML
//! document.
//!
//! Every configuration value normally traces back to a span in the document the user wrote, which
//! is what lets [`crate::parse_yaml`] point a diagnostic at the exact line that is wrong. Some
//! products also let a value arrive some other way — an environment variable or a command-line
//! flag that writes directly at a configuration path, bypassing the document entirely. Those
//! values have no span, so an error on one of them needs to name its real source instead.
//!
//! Use [`Injection::env`] or [`Injection::cli_flag`] to describe such a value, and pass the list to
//! [`ParseYamlOptions::inject`](crate::ParseYamlOptions::inject):
//!
//! ```rust
//! use apollo_configuration::ParseYamlOptions;
//! use apollo_configuration::configuration;
//! use apollo_configuration::provenance::Injection;
//! use serde_json::json;
//!
//! #[configuration]
//! struct Config {
//!     #[config(default = "https://default/".to_string())]
//!     endpoint: String,
//! }
//!
//! let config: Config = ParseYamlOptions::default()
//!     .inject(vec![Injection::env(
//!         &["endpoint"],
//!         json!("https://from-env/"),
//!         "MY_ENDPOINT",
//!     )])
//!     .parse("{}")
//!     .unwrap();
//!
//! assert_eq!(config.endpoint, "https://from-env/");
//! ```

use serde_json::Value;
use std::collections::BTreeMap;

/// Where a configuration value came from.
///
/// Every value has one of these. Most come from the document the user wrote; `EnvVar` and
/// `CliFlag` cover values written directly at a path by something other than the document, before
/// it is validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Provenance {
    /// The value came from the document, at this span.
    Yaml { span: miette::SourceSpan },
    /// An environment variable wrote this path directly.
    ///
    /// This is distinct from `${env.X}` substitution, which is written in the document and
    /// therefore has a [`Provenance::Yaml`] span of its own.
    EnvVar { name: String },
    /// A command-line flag wrote this path directly.
    CliFlag { flag: String },
}

impl Provenance {
    /// This value's [`InjectionSource`], or `None` for [`Provenance::Yaml`].
    pub(crate) fn as_injection_source(&self) -> Option<InjectionSource> {
        match self {
            Provenance::Yaml { .. } => None,
            Provenance::EnvVar { name } => Some(InjectionSource::EnvVar { name: name.clone() }),
            Provenance::CliFlag { flag } => Some(InjectionSource::CliFlag { flag: flag.clone() }),
        }
    }
}

impl std::fmt::Display for Provenance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.as_injection_source() {
            Some(source) => write!(
                f,
                "this value was set by {}, not by your configuration file",
                source.phrase()
            ),
            None => write!(f, "this value was set in your configuration file"),
        }
    }
}

/// Where an [`Injection`] wrote its value: the two ways a value can arrive at a configuration
/// path from outside the document.
///
/// Narrower than [`Provenance`] on purpose. [`Provenance::Yaml`] describes a document value, and
/// an injection never produces one; building [`Injection`]'s `provenance` field from this type
/// instead of [`Provenance`] makes that unrepresentable, rather than relying on the invariant
/// holding at runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InjectionSource {
    /// An environment variable wrote this path directly.
    EnvVar { name: String },
    /// A command-line flag wrote this path directly.
    CliFlag { flag: String },
}

impl InjectionSource {
    /// A noun phrase naming this source, for use inside a longer sentence: "the environment
    /// variable `X`" or "the command-line flag `Y`".
    pub(crate) fn phrase(&self) -> String {
        match self {
            InjectionSource::EnvVar { name } => format!("the environment variable `{name}`"),
            InjectionSource::CliFlag { flag } => format!("the command-line flag `{flag}`"),
        }
    }
}

impl From<InjectionSource> for Provenance {
    fn from(source: InjectionSource) -> Self {
        match source {
            InjectionSource::EnvVar { name } => Provenance::EnvVar { name },
            InjectionSource::CliFlag { flag } => Provenance::CliFlag { flag },
        }
    }
}

/// A value written at a configuration path by something other than the document, together with
/// where it came from.
#[derive(Debug, Clone)]
pub struct Injection {
    /// Path segments, outermost first: `["telemetry", "apollo", "endpoint"]`.
    pub(crate) path: Vec<String>,
    value: Value,
    pub(crate) provenance: InjectionSource,
}

impl Injection {
    /// An injected value that came from an environment variable.
    pub fn env(path: &[&str], value: Value, name: &str) -> Self {
        Self {
            path: path.iter().map(|s| s.to_string()).collect(),
            value,
            provenance: InjectionSource::EnvVar {
                name: name.to_string(),
            },
        }
    }

    /// An injected value that came from a command-line flag.
    pub fn cli_flag(path: &[&str], value: Value, flag: &str) -> Self {
        Self {
            path: path.iter().map(|s| s.to_string()).collect(),
            value,
            provenance: InjectionSource::CliFlag {
                flag: flag.to_string(),
            },
        }
    }
}

/// Which instance paths hold a value that did not come from the document.
///
/// Keyed by JSON pointer, so a path can be looked up directly from a `jsonschema` instance path.
/// Holds only injected paths — a document value's provenance is resolved from its span on demand,
/// not stored here.
///
/// Returned alongside the parsed configuration by
/// [`ParseYamlOptions::parse_with_provenance`](crate::ParseYamlOptions::parse_with_provenance), so
/// a caller can enumerate which paths were injected — for example, to tell an operator which
/// `${env.X}` line to write in the document instead of relying on the environment variable or
/// CLI flag that is quietly overriding it.
#[derive(Debug, Default, Clone)]
pub struct ProvenanceMap(BTreeMap<String, Provenance>);

impl ProvenanceMap {
    /// Provenance for an instance path, or for its nearest injected ancestor.
    ///
    /// Injecting an object writes every path underneath it too, so a validation error reported
    /// against a descendant path is still the injection's fault. Walking to the ancestor is what
    /// finds that.
    pub(crate) fn lookup(&self, pointer: &str) -> Option<&Provenance> {
        if let Some(found) = self.0.get(pointer) {
            return Some(found);
        }
        let mut cursor = pointer;
        while let Some(cut) = cursor.rfind('/') {
            cursor = &cursor[..cut];
            if cursor.is_empty() {
                break;
            }
            if let Some(found) = self.0.get(cursor) {
                return Some(found);
            }
        }
        None
    }

    /// Where the value at `pointer` came from: an injected source, or the document at the span
    /// `span_in_document` computes.
    ///
    /// `span_in_document` runs only on a miss, so a caller that resolves a document span some
    /// other expensive way doesn't pay for it when the path turns out to be injected.
    pub(crate) fn resolve(
        &self,
        pointer: &str,
        span_in_document: impl FnOnce() -> miette::SourceSpan,
    ) -> Provenance {
        match self.lookup(pointer) {
            Some(source) => source.clone(),
            None => Provenance::Yaml {
                span: span_in_document(),
            },
        }
    }

    /// True when no path was injected.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Every injected path, as a JSON pointer, in a stable order.
    ///
    /// Ordered because a caller reading these back -- or a diagnostic listing them -- should get
    /// the same answer every run; a hash map's iteration order is reshuffled per process.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(|k| k.as_str())
    }
}

/// An injection [`inject`] left unwritten because its path conflicted with an existing value,
/// together with the ancestor path where that value actually sits.
///
/// The conflict path is not always the injection's own path: injecting `a.b.c` when the document
/// already has a string at `a.b` conflicts at `a.b`, not `a.b.c` — see [`write_path`].
#[derive(Debug, Clone)]
pub(crate) struct RefusedInjection {
    pub(crate) injection: Injection,
    pub(crate) conflict_path: Vec<String>,
    /// Where the conflicting value at `conflict_path` came from, when it was an earlier
    /// injection in the same call rather than the document. `inject` builds the instance
    /// incrementally, so one injection can conflict with a path an earlier one already wrote.
    pub(crate) conflict_source: Option<Provenance>,
}

/// Write each injection into `instance`.
///
/// Returns the provenance of every path actually written, plus every injection whose path
/// conflicted with the document and was therefore left unwritten — see [`write_path`].
///
/// Runs before expansion, so an injected value containing `${env.X}` is still expanded.
pub(crate) fn inject(
    instance: &mut Value,
    injections: &[Injection],
) -> (ProvenanceMap, Vec<RefusedInjection>) {
    let mut map = ProvenanceMap::default();
    let mut refused = Vec::new();
    for item in injections {
        match write_path(instance, &item.path, item.value.clone()) {
            Ok(()) => {
                map.0
                    .insert(pointer_of(&item.path), item.provenance.clone().into());
            }
            Err(conflict_path) => {
                let conflict_source = map.lookup(&pointer_of(&conflict_path)).cloned();
                refused.push(RefusedInjection {
                    injection: item.clone(),
                    conflict_path,
                    conflict_source,
                });
            }
        }
    }
    (map, refused)
}

/// JSON pointer for a path, escaped per RFC 6901.
fn pointer_of(path: &[String]) -> String {
    let mut out = String::new();
    for segment in path {
        out.push('/');
        out.push_str(&escape_pointer_segment(segment));
    }
    out
}

/// Escape one JSON pointer segment per RFC 6901, the same way [`jsonschema::paths::Location`]
/// escapes a property name.
pub(crate) fn escape_pointer_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    jsonschema::paths::write_escaped_str(&mut out, segment);
    out
}

/// Convert a `serde_path_to_error` deserialize path into a [`jsonschema::paths::Location`], the
/// walk [`crate::YamlLocationData::resolve_error_path`] and [`pointer_of_error_path`] both need.
///
/// Returns `None` for a path segment serde could not attribute to a name or index
/// (`serde_path_to_error::Segment::Unknown`) — there is no location to point at in that case.
pub(crate) fn location_of_error_path(
    path: &serde_path_to_error::Path,
) -> Option<jsonschema::paths::Location> {
    let mut location = jsonschema::paths::Location::new();
    for segment in path.iter() {
        location = match segment {
            serde_path_to_error::Segment::Seq { index } => location.join(*index),
            serde_path_to_error::Segment::Map { key }
            | serde_path_to_error::Segment::Enum { variant: key } => location.join(key),
            serde_path_to_error::Segment::Unknown => return None,
        };
    }
    Some(location)
}

/// JSON pointer for a `serde_path_to_error` deserialize path, escaped the same way [`pointer_of`]
/// escapes an injection's path.
///
/// Returns `None` for a path segment serde could not attribute to a name or index
/// (`serde_path_to_error::Segment::Unknown`) — there is no pointer to look up in that case.
pub(crate) fn pointer_of_error_path(path: &serde_path_to_error::Path) -> Option<String> {
    location_of_error_path(path).map(|location| location.to_string())
}

/// Write `value` at `path`, creating intermediate objects as needed.
///
/// Returns the ancestor path already occupied by a non-object value, rather than clobbering it:
/// an injected path that contradicts the document's structure is a bug in whatever built the
/// injection. [`inject`] reports the conflict path this returns, so the caller learns about the
/// conflict — and where it actually is — instead of losing the override silently.
fn write_path(instance: &mut Value, path: &[String], value: Value) -> Result<(), Vec<String>> {
    let Some((last, parents)) = path.split_last() else {
        return Err(Vec::new());
    };
    let mut cursor = instance;
    let mut consumed = Vec::new();
    for segment in parents {
        let Some(object) = cursor.as_object_mut() else {
            return Err(consumed);
        };
        cursor = object
            .entry(segment.as_str())
            .or_insert_with(|| Value::Object(Default::default()));
        consumed.push(segment.clone());
    }
    match cursor.as_object_mut() {
        Some(object) => {
            object.insert(last.clone(), value);
            Ok(())
        }
        None => Err(consumed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn injections_beat_the_document_and_are_recorded() {
        let mut instance = json!({
            "telemetry": { "apollo": { "endpoint": "https://from-the-file/" } }
        });
        let (map, refused) = inject(
            &mut instance,
            &[Injection::env(
                &["telemetry", "apollo", "endpoint"],
                json!("https://from-the-env/"),
                "APOLLO_USAGE_REPORTING_INGRESS_URL",
            )],
        );

        assert!(refused.is_empty());
        assert_eq!(
            instance["telemetry"]["apollo"]["endpoint"],
            json!("https://from-the-env/"),
        );
        assert_eq!(
            map.lookup("/telemetry/apollo/endpoint"),
            Some(&Provenance::EnvVar {
                name: "APOLLO_USAGE_REPORTING_INGRESS_URL".to_string()
            }),
        );
        // A path the injection did not touch has no provenance and keeps its span.
        assert_eq!(map.lookup("/telemetry/apollo/other"), None);
    }

    #[test]
    fn intermediate_objects_are_created() {
        let mut instance = json!({});
        inject(
            &mut instance,
            &[Injection::cli_flag(
                &["supergraph", "listen"],
                json!("127.0.0.1:4000"),
                "--listen",
            )],
        );
        assert_eq!(instance["supergraph"]["listen"], json!("127.0.0.1:4000"));
    }

    #[test]
    fn provenance_is_inherited_by_descendants() {
        let mut instance = json!({});
        let (map, refused) = inject(
            &mut instance,
            &[Injection::env(
                &["telemetry", "apollo"],
                json!({ "endpoint": 42 }),
                "SOME_VAR",
            )],
        );
        assert!(refused.is_empty());
        // The error will be reported against the descendant, but the injection is at fault.
        assert_eq!(
            map.lookup("/telemetry/apollo/endpoint"),
            Some(&Provenance::EnvVar {
                name: "SOME_VAR".to_string()
            }),
        );
    }

    #[test]
    fn a_path_contradicting_the_document_is_refused_not_clobbered() {
        let mut instance = json!({ "supergraph": "not-an-object" });
        let (map, refused) = inject(
            &mut instance,
            &[Injection::env(
                &["supergraph", "listen"],
                json!("127.0.0.1:4000"),
                "SOME_VAR",
            )],
        );
        assert_eq!(instance["supergraph"], json!("not-an-object"));
        assert_eq!(refused.len(), 1);
        assert_eq!(map.lookup("/supergraph/listen"), None);
        // Nothing else injected the conflicting value, so it must be blamed on the document.
        assert_eq!(refused[0].conflict_source, None);
    }

    #[test]
    fn a_conflict_with_an_earlier_injection_is_attributed_to_it_not_the_document() {
        let mut instance = json!({});
        let (_map, refused) = inject(
            &mut instance,
            &[
                Injection::env(&["a", "b"], json!("not-an-object"), "FIRST_VAR"),
                Injection::cli_flag(&["a", "b", "c"], json!("value"), "--flag"),
            ],
        );
        assert_eq!(refused.len(), 1);
        assert_eq!(
            refused[0].conflict_source,
            Some(Provenance::EnvVar {
                name: "FIRST_VAR".to_string()
            }),
            "the conflict is with the first injection, not the document"
        );
    }

    #[test]
    fn an_empty_path_injection_is_refused_not_silently_dropped() {
        let mut instance = json!({});
        let (map, refused) = inject(
            &mut instance,
            &[Injection::env(&[], json!("ignored"), "SOME_VAR")],
        );
        assert!(map.is_empty());
        assert_eq!(refused.len(), 1);
    }
}
