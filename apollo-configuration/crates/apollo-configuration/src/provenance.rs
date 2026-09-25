//! Sources for configuration values supplied through [`Injection`].
//!
//! # Example
//!
//! ```rust
//! use apollo_configuration::ConfigParser;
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
//! let parser = ConfigParser::<Config>::builder()
//!     .inject(vec![Injection::env(
//!         &["endpoint"],
//!         json!("https://from-env/"),
//!         "MY_ENDPOINT",
//!     )])
//!     .build()
//!     .unwrap();
//! let config = parser.parse_yaml("{}").unwrap();
//!
//! assert_eq!(config.endpoint, "https://from-env/");
//! ```

use jsonschema::paths::Location;
use serde_json::Value;
use std::collections::BTreeMap;

/// The source of an injected value or an intermediate object created by an injection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Provenance {
    Set { source: InjectionSource },
    // Attribute errors on created containers, but not on missing sibling fields.
    CreatedBy { source: InjectionSource },
}

impl Provenance {
    pub(crate) fn source(&self) -> &InjectionSource {
        match self {
            Provenance::Set { source } | Provenance::CreatedBy { source } => source,
        }
    }

    fn is_inherited_by_descendants(&self) -> bool {
        !matches!(self, Provenance::CreatedBy { .. })
    }
}

impl std::fmt::Display for Provenance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Provenance::Set { source } => write!(
                f,
                "this value was set by {source}, not by your configuration file"
            ),
            Provenance::CreatedBy { source } => write!(
                f,
                "this section is here because {source} set a value inside it; your configuration \
                 file does not mention it"
            ),
        }
    }
}

/// The environment variable or command-line flag that supplied an injected value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InjectionSource {
    EnvVar { name: String },
    CliFlag { flag: String },
}

impl std::fmt::Display for InjectionSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InjectionSource::EnvVar { name } => write!(f, "the environment variable `{name}`"),
            InjectionSource::CliFlag { flag } => write!(f, "the command-line flag `{flag}`"),
        }
    }
}

/// A configuration value and the environment variable or command-line flag that supplied it.
///
/// Build with [`Injection::env`] or [`Injection::cli_flag`] and pass to
/// [`ConfigParserBuilder::inject`](crate::ConfigParserBuilder::inject).
///
/// Path segments name object keys, outermost first: `["telemetry", "apollo", "endpoint"]`.
#[derive(Debug, Clone)]
pub struct Injection {
    pub(crate) path: Vec<String>,
    value: Value,
    pub(crate) provenance: InjectionSource,
}

impl Injection {
    /// Supply `value` at `path`, naming the environment variable `name` in diagnostics.
    pub fn env(path: &[&str], value: Value, name: &str) -> Self {
        Self {
            path: path.iter().map(|s| s.to_string()).collect(),
            value,
            provenance: InjectionSource::EnvVar {
                name: name.to_string(),
            },
        }
    }

    /// Supply `value` at `path`, naming the command-line flag `flag` in diagnostics.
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

/// Sources for injected values and created containers, keyed by JSON pointer.
#[derive(Debug, Default, Clone)]
pub(crate) struct ProvenanceMap {
    responsible: BTreeMap<String, Provenance>,
}

impl ProvenanceMap {
    /// Injections below an existing document container, excluding intermediate created objects.
    pub(crate) fn descendants<'a>(
        &'a self,
        pointer: &'a str,
    ) -> impl Iterator<Item = &'a Provenance> {
        self.responsible.iter().filter_map(move |(path, source)| {
            (path
                .strip_prefix(pointer)
                .is_some_and(|tail| tail.starts_with('/'))
                && matches!(source, Provenance::Set { .. }))
            .then_some(source)
        })
    }

    /// Provenance for this path or its nearest ancestor with inheritable provenance.
    pub(crate) fn lookup(&self, pointer: &str) -> Option<&Provenance> {
        if let Some(found) = self.responsible.get(pointer) {
            return Some(found);
        }
        let mut cursor = pointer;
        while let Some(cut) = cursor.rfind('/') {
            cursor = &cursor[..cut];
            if cursor.is_empty() {
                break;
            }
            if let Some(found) = self.responsible.get(cursor)
                && found.is_inherited_by_descendants()
            {
                return Some(found);
            }
        }
        None
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.responsible.is_empty()
    }
}

/// Why [`inject`] left an injection unwritten.
#[derive(Debug, Clone)]
pub(crate) enum RefusalReason {
    NoPath,
    /// A non-object ancestor blocks the path.
    Conflict,
    /// The target is a populated object.
    OccupiedObject,
    Duplicate,
    /// An earlier injection wrote an ancestor or descendant of this path.
    Overlap,
}

/// A rejected injection and the path that blocked it.
#[derive(Debug, Clone)]
pub(crate) struct RefusedInjection {
    pub(crate) reason: RefusalReason,
    pub(crate) injection: Injection,
    /// May be an ancestor: writing `a.b.c` conflicts at `a.b` when `a.b` is a scalar.
    pub(crate) conflict_path: Vec<String>,
    /// `None` when the conflicting value came from YAML.
    pub(crate) conflict_source: Option<Provenance>,
}

impl std::fmt::Display for RefusedInjection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let source = &self.injection.provenance;
        let path = self.injection.path.join(".");
        let conflict_path = self.conflict_path.join(".");
        let blame = self.conflict_source.as_ref().map(Provenance::source);
        match self.reason {
            RefusalReason::NoPath => {
                write!(f, "{source} was given no configuration path to write to")
            }
            RefusalReason::OccupiedObject => write!(
                f,
                "{source} sets `{path}`, but `{conflict_path}` already has settings in it that \
                 writing over it would drop"
            ),
            RefusalReason::Overlap => match blame {
                Some(other) => write!(
                    f,
                    "{source} sets `{path}`, which overlaps `{conflict_path}`, already set by \
                     {other}"
                ),
                None => write!(f, "`{path}` overlaps `{conflict_path}`, which was also set"),
            },
            RefusalReason::Duplicate => match blame {
                Some(other) => write!(f, "{other} and {source} both set `{path}`"),
                None => write!(f, "`{path}` was set more than once"),
            },
            RefusalReason::Conflict => match blame {
                Some(other) => write!(
                    f,
                    "{source} sets `{path}`, but {other} already set a non-object value at \
                     `{conflict_path}`"
                ),
                // A document that is itself a scalar has no path to name.
                None if self.conflict_path.is_empty() => write!(
                    f,
                    "{source} sets `{path}`, but the document already has a non-object value at \
                     the document itself"
                ),
                None => write!(
                    f,
                    "{source} sets `{path}`, but the document already has a non-object value at \
                     `{conflict_path}`"
                ),
            },
        }
    }
}

/// Apply injections, returning their sources and any refusals.
pub(crate) fn inject(
    instance: &mut Value,
    injections: &[Injection],
) -> (ProvenanceMap, Vec<RefusedInjection>) {
    let mut map = ProvenanceMap::default();
    let mut refused = Vec::new();
    // Keep the original segments to name conflicting paths in diagnostics.
    let mut written: Vec<(String, &[String])> = Vec::new();

    for item in injections {
        let pointer = pointer_of(&item.path);

        // Overlapping injections can overwrite values while leaving stale provenance.
        if let Some((other_pointer, other_path)) = written
            .iter()
            .find(|(existing, _)| pointers_overlap(existing, &pointer))
        {
            refused.push(RefusedInjection {
                reason: if *other_pointer == pointer {
                    RefusalReason::Duplicate
                } else {
                    RefusalReason::Overlap
                },
                injection: item.clone(),
                conflict_path: other_path.to_vec(),
                conflict_source: map.responsible.get(other_pointer).cloned(),
            });
            continue;
        }

        match write_path(instance, &item.path, item.value.clone()) {
            Ok(created) => {
                for container in created {
                    map.responsible.insert(
                        pointer_of(&container),
                        Provenance::CreatedBy {
                            source: item.provenance.clone(),
                        },
                    );
                }
                map.responsible.insert(
                    pointer.clone(),
                    Provenance::Set {
                        source: item.provenance.clone(),
                    },
                );
                written.push((pointer, &item.path));
            }
            Err((conflict_path, reason)) => {
                let conflict_source = map.lookup(&pointer_of(&conflict_path)).cloned();
                refused.push(RefusedInjection {
                    reason,
                    injection: item.clone(),
                    conflict_path,
                    conflict_source,
                });
            }
        }
    }
    (map, refused)
}

/// Whether two JSON pointers name the same path, or one contains the other.
///
/// Compared at segment boundaries, so `/a/bc` does not count as being inside `/a/b`.
fn pointers_overlap(a: &str, b: &str) -> bool {
    fn contains(outer: &str, inner: &str) -> bool {
        inner.len() > outer.len()
            && inner.as_bytes()[outer.len()] == b'/'
            && inner.starts_with(outer)
    }
    a == b || contains(a, b) || contains(b, a)
}

// Use jsonschema's escaping so injection paths match validation error paths.
fn pointer_of(path: &[String]) -> String {
    path.iter()
        .fold(Location::new(), |location, segment| {
            location.join(segment.as_str())
        })
        .to_string()
}

/// Convert a deserialization error path into a [`Location`].
///
/// Returns `None` if any segment is `serde_path_to_error::Segment::Unknown`.
pub(crate) fn location_of_error_path(path: &serde_path_to_error::Path) -> Option<Location> {
    let mut location = Location::new();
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

/// Check whether `path` can be written and list the containers it would create.
///
/// On failure, return the conflicting path and reason.
// Check before writing so rejected injections leave the document unchanged.
fn plan_write(
    instance: &Value,
    path: &[String],
) -> Result<Vec<Vec<String>>, (Vec<String>, RefusalReason)> {
    let Some((last, parents)) = path.split_last() else {
        return Err((Vec::new(), RefusalReason::NoPath));
    };
    let mut cursor = Some(instance);
    let mut consumed: Vec<String> = Vec::new();
    let mut created: Vec<Vec<String>> = Vec::new();
    for segment in parents {
        if let Some(value) = cursor {
            let Some(object) = value.as_object() else {
                return Err((consumed, RefusalReason::Conflict));
            };
            cursor = object.get(segment.as_str());
        }
        consumed.push(segment.clone());
        if cursor.is_none() {
            created.push(consumed.clone());
        }
    }
    if let Some(value) = cursor
        && !value.is_object()
    {
        return Err((consumed, RefusalReason::Conflict));
    }

    if let Some(existing) = cursor.and_then(|value| value.as_object()?.get(last))
        && existing
            .as_object()
            .is_some_and(|object| !object.is_empty())
    {
        consumed.push(last.clone());
        return Err((consumed, RefusalReason::OccupiedObject));
    }

    Ok(created)
}

/// Write `value` at `path`, creating missing containers.
///
/// Returns the paths of created containers.
fn write_path(
    instance: &mut Value,
    path: &[String],
    value: Value,
) -> Result<Vec<Vec<String>>, (Vec<String>, RefusalReason)> {
    let created = plan_write(instance, path)?;
    let (last, parents) = path
        .split_last()
        .expect("plan_write rejects an empty path before this point");

    let mut cursor = instance;
    for segment in parents {
        cursor = cursor
            .as_object_mut()
            .expect("plan_write checked every parent is an object or absent")
            .entry(segment.as_str())
            .or_insert_with(|| Value::Object(Default::default()));
    }
    cursor
        .as_object_mut()
        .expect("plan_write checked the leaf's container is an object or absent")
        .insert(last.clone(), value);
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn descendants_use_pointer_boundaries_and_skip_created_containers() {
        let mut instance = json!({"a/b": {}});
        let (map, refused) = inject(
            &mut instance,
            &[
                Injection::env(&["a/b", "nested", "value"], json!("x"), "NESTED"),
                Injection::env(&["a/bc"], json!("y"), "SIBLING"),
            ],
        );
        assert!(refused.is_empty());
        let descendants: Vec<_> = map.descendants("/a~1b").collect();
        assert_eq!(descendants, vec![map.lookup("/a~1b/nested/value").unwrap()]);
        assert_eq!(map.descendants("").count(), 2);
        assert_eq!(map.descendants("/a~1b/nested/value").count(), 0);
    }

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
            Some(&Provenance::Set {
                source: InjectionSource::EnvVar {
                    name: "APOLLO_USAGE_REPORTING_INGRESS_URL".to_string()
                }
            }),
        );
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
        assert_eq!(
            map.lookup("/telemetry/apollo/endpoint"),
            Some(&Provenance::Set {
                source: InjectionSource::EnvVar {
                    name: "SOME_VAR".to_string()
                }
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
            Some(Provenance::Set {
                source: InjectionSource::EnvVar {
                    name: "FIRST_VAR".to_string()
                }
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

    #[test]
    fn a_numeric_path_segment_is_an_object_key() {
        let mut instance = json!({});
        let (_map, refused) = inject(
            &mut instance,
            &[Injection::env(&["items", "0"], json!("x"), "SOME_VAR")],
        );
        assert!(refused.is_empty());
        assert_eq!(instance, json!({ "items": { "0": "x" } }));
        assert!(instance["items"].is_object());
    }
}
