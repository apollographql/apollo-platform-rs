//! Tracking where a configuration value came from, for values that never had a place in the YAML
//! document.
//!
//! Every configuration value normally traces back to a span in the document the user wrote, which
//! is what lets [`crate::parse_yaml`] point a diagnostic at the exact line that is wrong. Some
//! products also let a value arrive some other way — an environment variable or a command-line
//! flag that writes directly at a configuration path, bypassing the document entirely. Those
//! values have no span, so an error on one of them needs to name its real source instead.
//!
//! # Injection is not `${env.X}`
//!
//! These two are easy to confuse, and only one of them needs anything from this module.
//!
//! `${env.X}` is text the operator wrote. The key it sits under has a line in the document.
//! Expansion swaps the placeholder for the variable's value in place. The span still points at
//! the line the operator wrote, so a diagnostic has somewhere to point without help.
//!
//! An injection is for a value the operator wrote nowhere at all. The host reads the variable or
//! the flag, decides for itself which configuration path that corresponds to, and supplies it
//! here. The document may say nothing about the path, and often says nothing at all. That is the
//! value with no span, and the one this module exists for.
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

use jsonschema::paths::Location;
use serde_json::Value;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Why a configuration value or path is not the document's doing.
///
/// Only ever reached through [`ProvenanceMap::lookup`], where the absence of an entry is what
/// says a value came from the document -- and a document value has its own span to label, so
/// there is nothing to record for it.
///
/// [`Set`](Self::Set) covers a value an injection wrote at that path. It names the source to
/// blame, because there is no span.
///
/// [`CreatedBy`](Self::CreatedBy) answers a different question. [`Set`](Self::Set) says who set
/// the value here. It says why this path is here at all, for a container an injection had to
/// create on its way to somewhere deeper. Nothing set a value there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Provenance {
    /// An injection wrote this path directly.
    ///
    /// This is distinct from `${env.X}` substitution, which is written in the document and
    /// therefore keeps a span of its own.
    Set { source: InjectionSource },
    /// This path is a container that exists only because an injection wrote a value inside it.
    ///
    /// An injection names a whole path, and the document need not have any of it. Injecting
    /// `telemetry.apollo.endpoint` into the document `{}` has to create `telemetry` and
    /// `telemetry.apollo` as empty objects before there is anywhere to put the value. Both get
    /// this variant. The leaf the injection was aiming at gets [`Set`](Self::Set), because that
    /// is where the source really did set a value.
    ///
    /// The distinction shows up when a validation error lands on the container rather than on the
    /// injected leaf. `jsonschema` reports a missing required property at the object, not at the
    /// absent field. An error about a sibling of the injected value therefore arrives at this
    /// path. Both of the obvious answers are wrong there. Naming the source the way
    /// [`Set`](Self::Set) does blames it for a field it never mentioned. Recording nothing leaves
    /// the error with no span, pointing at byte 0 of a document that does not mention the path.
    ///
    /// So this variant names the source as the reason the section exists, rather than as the
    /// thing that set the value. A descendant looking for its nearest responsible ancestor walks
    /// straight past it too.
    CreatedBy { source: InjectionSource },
}

impl Provenance {
    /// The injection this path is answerable to.
    pub(crate) fn source(&self) -> &InjectionSource {
        match self {
            Provenance::Set { source } | Provenance::CreatedBy { source } => source,
        }
    }

    /// Whether a descendant of this path inherits this provenance.
    ///
    /// An injected *value* owns everything under it -- injecting an object makes its whole subtree
    /// the injection's doing. A container the injection merely brought into existence does not:
    /// its other keys are absent, defaulted, or missing-and-required, and none of that is the
    /// injection's.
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

/// Where an [`Injection`] wrote its value: the two ways a value can arrive at a configuration
/// path from outside the document.
///
/// Narrower than [`Provenance`] on purpose. [`Provenance::CreatedBy`] describes a container an
/// injection created rather than a value it set, and an injection never asks for one; building
/// [`Injection`]'s `provenance` field from this type instead of [`Provenance`] makes that
/// unrepresentable, rather than relying on the invariant holding at runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InjectionSource {
    /// An environment variable wrote this path directly.
    EnvVar { name: String },
    /// A command-line flag wrote this path directly.
    CliFlag { flag: String },
}

/// Renders as a noun phrase naming the source, for use inside a longer sentence: "the
/// environment variable `X`" or "the command-line flag `Y`".
impl std::fmt::Display for InjectionSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InjectionSource::EnvVar { name } => write!(f, "the environment variable `{name}`"),
            InjectionSource::CliFlag { flag } => write!(f, "the command-line flag `{flag}`"),
        }
    }
}

/// A value written at a configuration path by something other than the document, together with
/// where it came from.
///
/// Build one with [`Injection::env`] or [`Injection::cli_flag`]. The module documentation covers
/// when a value needs one, and how this differs from writing `${env.X}` in the document.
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
/// Keyed by JSON pointer, so an instance path a `jsonschema` error reports is a key here as it
/// stands. Only injected paths are stored. A document value's provenance is resolved from its
/// span on demand.
///
/// Reached through `ParseYamlOptions::parse_with_provenance`, which is crate-internal for now:
/// the map answers "which `${env.X}` line would make this override explicit in the document",
/// and exposing that to callers waits on a decision about the shape it should take.
#[derive(Debug, Default, Clone)]
pub(crate) struct ProvenanceMap {
    /// Every path an injection is answerable for, including the containers it had to create on
    /// the way. This is what [`Self::lookup`] searches, so an error against a container that only
    /// exists because of an injection is still attributed to it.
    responsible: BTreeMap<String, Provenance>,
    /// Only the paths a caller actually asked to set. This is what [`Self::paths`] reports: a
    /// container brought into being along the way is not somewhere an operator would write an
    /// `${env.X}` line.
    requested: BTreeSet<String>,
}

impl ProvenanceMap {
    /// Provenance for an instance path, or for its nearest injected ancestor.
    ///
    /// Injecting an object writes every path underneath it too, so a validation error reported
    /// against a descendant path is still the injection's fault. Walking to the ancestor is what
    /// finds that.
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

    /// True when nothing was injected, so every value came from the document.
    pub(crate) fn is_empty(&self) -> bool {
        self.responsible.is_empty()
    }

    /// Every injected path, as a JSON pointer, in a stable order.
    ///
    /// Ordered because a caller reading these back -- or a diagnostic listing them -- should get
    /// the same answer every run; a hash map's iteration order is reshuffled per process.
    #[cfg(test)]
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.requested.iter().map(|k| k.as_str())
    }
}

/// Why [`inject`] left an injection unwritten.
#[derive(Debug, Clone)]
pub(crate) enum RefusalReason {
    /// The injection named no configuration path at all, so there is nothing to write to.
    NoPath,
    /// A non-object value already sits at `conflict_path`, so there is nowhere to write.
    Conflict,
    /// A populated object already sits at `conflict_path`. Writing would drop every key under it,
    /// including ones set deliberately that this injection says nothing about.
    OccupiedObject,
    /// An earlier injection in the same call already wrote this exact path. Applying both would
    /// mean one silently winning, and a later diagnostic naming only that one -- telling an
    /// operator that a variable they never set is at fault.
    Duplicate,
    /// An earlier injection in the same call already wrote a path this one contains, or is
    /// contained by. Writing both would drop one of them: an ancestor write replaces the whole
    /// subtree a descendant write put there, and a descendant write lands inside a value the
    /// ancestor already owns.
    Overlap,
}

/// An injection [`inject`] left unwritten, and what stood in its way.
///
/// The conflict path is not always the injection's own path: injecting `a.b.c` when the document
/// already has a string at `a.b` conflicts at `a.b`, not `a.b.c` — see [`write_path`].
#[derive(Debug, Clone)]
pub(crate) struct RefusedInjection {
    pub(crate) reason: RefusalReason,
    pub(crate) injection: Injection,
    pub(crate) conflict_path: Vec<String>,
    /// Where the conflicting value at `conflict_path` came from, when it was an earlier
    /// injection in the same call rather than the document. `inject` builds the instance
    /// incrementally, so one injection can conflict with a path an earlier one already wrote.
    pub(crate) conflict_source: Option<Provenance>,
}

/// Explains the refusal to an operator, naming the source that set the value and the path
/// already occupied.
impl std::fmt::Display for RefusedInjection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let source = &self.injection.provenance;
        let path = self.injection.path.join(".");
        let conflict_path = self.conflict_path.join(".");
        // Set only when the value in the way was an earlier injection rather than the document,
        // so that the message names it instead of blaming the document for it.
        let blame = self.conflict_source.as_ref().map(Provenance::source);
        match self.reason {
            RefusalReason::NoPath => {
                write!(f, "{source} was given no configuration path to write to")
            }
            // A section with settings already in it is not a "non-object value", and telling an
            // operator to go find a scalar that isn't there sends them looking for the wrong
            // thing. Worded without naming the other source, because the settings can equally be
            // the document's or an earlier injection's.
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
    // Each path written so far, with the pointer form used for comparison. An overlap check needs
    // the original segments back to name the other path in the refusal message.
    let mut written: Vec<(String, Vec<String>)> = Vec::new();

    for item in injections {
        let pointer = pointer_of(&item.path);

        // Two injections whose paths overlap cannot both take effect: writing the ancestor
        // replaces the whole subtree the descendant put there, and writing the descendant lands
        // inside a value the ancestor already owns. Either way one is lost, while the map goes on
        // attributing the lost path to whoever wrote it -- pointing an operator at a source whose
        // value is not the one in effect.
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
                conflict_path: other_path.clone(),
                conflict_source: map.responsible.get(other_pointer).cloned(),
            });
            continue;
        }

        match write_path(instance, &item.path, item.value.clone()) {
            Ok(created) => {
                // A container this injection brought into existence belongs to it too: an error
                // reported against one has no line in the document to point at.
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
                map.requested.insert(pointer.clone());
                written.push((pointer, item.path.clone()));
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

/// JSON pointer for a path, built the same way `jsonschema` builds the instance paths its
/// validation errors report -- these strings are looked up against those.
fn pointer_of(path: &[String]) -> String {
    path.iter()
        .fold(Location::new(), |location, segment| {
            location.join(segment.as_str())
        })
        .to_string()
}

/// Convert a `serde_path_to_error` deserialize path into a [`Location`], the walk every caller
/// that has to look a deserialize failure up by path needs.
///
/// Returns `None` for a path segment serde could not attribute to a name or index
/// (`serde_path_to_error::Segment::Unknown`) — there is no location to point at in that case.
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

/// Where `path` would write, without touching `instance`.
///
/// Returns the container paths the write would have to create, or the path of the value standing
/// in the way together with why it stands there -- a non-object ancestor, or a populated object at
/// `path` itself. Separated from the write so a refusal never leaves a half-written tree behind.
/// Later injections in the same call are then evaluated against the document as it was, which
/// makes the set of refusals depend on the inputs rather than on the order they were tried in.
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

    // Replacing a scalar is what an override is for. Replacing a populated object is not: every
    // key under it disappears, including ones the document set deliberately and this injection
    // says nothing about.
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

/// Write `value` at `path`, creating the containers along the way.
///
/// Returns the container paths it created, so [`inject`] can attribute them too: a validation
/// error reported against a container that exists only because of an injection is the
/// injection's doing, and without an entry it would fall back to a span into a document that
/// says nothing about that path.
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
}
