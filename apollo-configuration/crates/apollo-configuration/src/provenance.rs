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

use serde_json::Value;
use std::collections::BTreeMap;
use std::collections::BTreeSet;

/// Where a configuration value came from, or why a path exists at all.
///
/// [`Yaml`](Self::Yaml) covers a value the operator wrote. It carries the span to label.
/// [`EnvVar`](Self::EnvVar) and [`CliFlag`](Self::CliFlag) cover one an injection wrote at that
/// path instead. [`Transformed`](Self::Transformed) covers one a
/// [`ParseYamlOptions::transform`](crate::ParseYamlOptions::transform) hook wrote or moved while
/// reshaping the document. None of those three has a span, so each names its source to blame
/// instead.
///
/// [`CreatedBy`](Self::CreatedBy) answers a different question from the other four. They say who
/// set the value here. It says why this path is here at all, for a container an injection had to
/// create on its way to somewhere deeper. Nothing set a value there.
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
    /// This path is a container that exists only because an injection wrote a value inside it.
    ///
    /// An injection names a whole path, and the document need not have any of it. Injecting
    /// `telemetry.apollo.endpoint` into the document `{}` has to create `telemetry` and
    /// `telemetry.apollo` as empty objects before there is anywhere to put the value. Both get
    /// this variant. The leaf the injection was aiming at gets [`EnvVar`](Self::EnvVar) or
    /// [`CliFlag`](Self::CliFlag), because that is where the source really did set a value.
    ///
    /// The distinction shows up when a validation error lands on the container rather than on the
    /// injected leaf. `jsonschema` reports a missing required property at the object, not at the
    /// absent field. An error about a sibling of the injected value therefore arrives at this
    /// path. Both of the obvious answers are wrong there. Naming the source the way the other
    /// variants do blames it for a field it never mentioned. Recording nothing leaves the error
    /// with no span, pointing at byte 0 of a document that does not mention the path.
    ///
    /// So this variant names the source as the reason the section exists, rather than as the
    /// thing that set the value. `is_inherited_by_descendants` returns false for it too: a
    /// descendant looking for its nearest responsible ancestor walks straight past.
    CreatedBy { source: InjectionSource },
    /// A [`ParseYamlOptions::transform`](crate::ParseYamlOptions::transform) hook wrote or moved
    /// this value while reshaping the document, before injection, expansion, and validation ran.
    ///
    /// The document the user wrote may still hold this value's literal text somewhere else, under
    /// whatever path the hook read it from -- there is no reliable way to point at that location
    /// once the hook has run, so a diagnostic on a transformed value names the hook by `name`
    /// instead of a span.
    Transformed { name: String },
}

impl Provenance {
    /// This value's [`InjectionSource`], or `None` for [`Provenance::Yaml`] and
    /// [`Provenance::Transformed`].
    pub(crate) fn as_injection_source(&self) -> Option<InjectionSource> {
        match self {
            Provenance::Yaml { .. } | Provenance::Transformed { .. } => None,
            Provenance::EnvVar { name } => Some(InjectionSource::EnvVar { name: name.clone() }),
            Provenance::CliFlag { flag } => Some(InjectionSource::CliFlag { flag: flag.clone() }),
            Provenance::CreatedBy { source } => Some(source.clone()),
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
            Provenance::CreatedBy { source } => write!(
                f,
                "this section is here because {} set a value inside it; your configuration file \
                 does not mention it",
                source.phrase()
            ),
            Provenance::Transformed { name } => write!(
                f,
                "this value was written by the configuration transform `{name}`, not read from \
                 this location in your file"
            ),
            other => match other.as_injection_source() {
                Some(source) => write!(
                    f,
                    "this value was set by {}, not by your configuration file",
                    source.phrase()
                ),
                None => write!(f, "this value was set in your configuration file"),
            },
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
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.requested.is_empty()
    }

    /// Every injected path, as a JSON pointer, in a stable order.
    ///
    /// Ordered because a caller reading these back -- or a diagnostic listing them -- should get
    /// the same answer every run; a hash map's iteration order is reshuffled per process.
    #[cfg(test)]
    pub(crate) fn paths(&self) -> impl Iterator<Item = &str> {
        self.requested.iter().map(|k| k.as_str())
    }

    /// Add every entry of `other` to this map, in place. An entry present in both keeps `other`'s
    /// value.
    ///
    /// Used to combine [`diff_transformed`]'s output with [`inject`]'s: injection runs after a
    /// transform and writes directly at the paths it names, so it is the more specific and more
    /// recent instruction for any path the two disagree about.
    pub(crate) fn merge(&mut self, other: ProvenanceMap) {
        self.responsible.extend(other.responsible);
        self.requested.extend(other.requested);
    }
}

/// Record [`Provenance::Transformed`] for every path in `new` that does not match what `old` had
/// at the same path.
///
/// Stops descending once a path differs, the same shape [`inject`] leaves for an injected object:
/// a validation error on any path beneath a changed one still attributes to `name`, through
/// [`ProvenanceMap::lookup`]'s walk to the nearest recorded ancestor.
///
/// Only recurses through object keys present in both `old` and `new`. An array that differs at
/// all is recorded as changed in full, at the array's own path: an element moving to a different
/// index is indistinguishable from every following index shifting by one, so matching elements up
/// pairwise would attribute unrelated array entries to the transform.
pub(crate) fn diff_transformed(old: &Value, new: &Value, name: &str) -> ProvenanceMap {
    let mut map = ProvenanceMap::default();
    diff_transformed_into(old, new, &mut Vec::new(), name, &mut map);
    map
}

fn diff_transformed_into(
    old: &Value,
    new: &Value,
    path: &mut Vec<String>,
    name: &str,
    map: &mut ProvenanceMap,
) {
    match (old.as_object(), new.as_object()) {
        (Some(old_fields), Some(new_fields)) => {
            for (key, new_value) in new_fields {
                path.push(key.clone());
                match old_fields.get(key) {
                    Some(old_value) => diff_transformed_into(old_value, new_value, path, name, map),
                    None => mark_transformed(path, name, map),
                }
                path.pop();
            }
        }
        _ if old != new => mark_transformed(path, name, map),
        _ => {}
    }
}

fn mark_transformed(path: &[String], name: &str, map: &mut ProvenanceMap) {
    // A transformed path is somewhere a value deliberately came from outside the document, the
    // same as an injected one -- not an incidental container created on the way to one -- so it
    // belongs in both collections.
    let pointer = pointer_of(path);
    map.responsible.insert(
        pointer.clone(),
        Provenance::Transformed {
            name: name.to_string(),
        },
    );
    map.requested.insert(pointer);
}

/// Why [`inject`] left an injection unwritten.
#[derive(Debug, Clone)]
pub(crate) enum RefusalReason {
    /// A non-object value already sits at `conflict_path`, so there is nowhere to write.
    Conflict,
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
                map.responsible
                    .insert(pointer.clone(), item.provenance.clone().into());
                map.requested.insert(pointer.clone());
                written.push((pointer, item.path.clone()));
            }
            Err(conflict_path) => {
                let conflict_source = map.lookup(&pointer_of(&conflict_path)).cloned();
                refused.push(RefusedInjection {
                    reason: RefusalReason::Conflict,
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
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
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

/// Where `path` would write, without touching `instance`.
///
/// Returns the container paths the write would have to create, or the path of the value standing
/// in the way -- a non-object ancestor, or a populated object at `path` itself. Separated from
/// the write so a refusal never leaves a half-written tree behind. Later injections in the same
/// call are then evaluated against the document as it was, which makes the set of refusals depend
/// on the inputs rather than on the order they were tried in.
fn plan_write(instance: &Value, path: &[String]) -> Result<Vec<Vec<String>>, Vec<String>> {
    let Some((last, parents)) = path.split_last() else {
        return Err(Vec::new());
    };
    let mut cursor = Some(instance);
    let mut consumed: Vec<String> = Vec::new();
    let mut created: Vec<Vec<String>> = Vec::new();
    for segment in parents {
        if let Some(value) = cursor {
            let Some(object) = value.as_object() else {
                return Err(consumed);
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
        return Err(consumed);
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
        return Err(consumed);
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
) -> Result<Vec<Vec<String>>, Vec<String>> {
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

    #[test]
    fn diff_transformed_marks_only_the_changed_leaf() {
        let old = json!({ "a": { "b": 1, "c": 2 } });
        let new = json!({ "a": { "b": 1, "c": 3 } });

        let map = diff_transformed(&old, &new, "test-migration");

        assert_eq!(
            map.lookup("/a/c"),
            Some(&Provenance::Transformed {
                name: "test-migration".to_string()
            })
        );
        // Unaffected sibling keeps no recorded provenance, so it still resolves from the document.
        assert_eq!(map.lookup("/a/b"), None);
    }

    #[test]
    fn diff_transformed_marks_a_renamed_key_at_its_new_path() {
        let old = json!({ "legacy_password": "hunter2" });
        let new = json!({ "password": "hunter2" });

        let map = diff_transformed(&old, &new, "rename-password");

        assert_eq!(
            map.lookup("/password"),
            Some(&Provenance::Transformed {
                name: "rename-password".to_string()
            })
        );
    }

    #[test]
    fn diff_transformed_marks_a_whole_changed_array_rather_than_matching_by_index() {
        let old = json!({ "items": [1, 2, 3] });
        let new = json!({ "items": [0, 1, 2, 3] });

        let map = diff_transformed(&old, &new, "test-migration");

        assert_eq!(
            map.lookup("/items"),
            Some(&Provenance::Transformed {
                name: "test-migration".to_string()
            })
        );
        // A descendant path resolves through the array's own recorded path, not by pretending the
        // shifted indices still line up with the old array.
        assert_eq!(
            map.lookup("/items/2"),
            Some(&Provenance::Transformed {
                name: "test-migration".to_string()
            })
        );
    }

    #[test]
    fn diff_transformed_finds_nothing_when_the_document_is_unchanged() {
        let value = json!({ "a": { "b": 1 } });
        assert!(diff_transformed(&value, &value, "no-op").is_empty());
    }

    /// Build a map the way `mark_transformed` does, for tests that assemble one by hand.
    fn transformed_at(pointer: &str, name: &str) -> ProvenanceMap {
        let mut map = ProvenanceMap::default();
        map.responsible.insert(
            pointer.to_string(),
            Provenance::Transformed {
                name: name.to_string(),
            },
        );
        map.requested.insert(pointer.to_string());
        map
    }

    #[test]
    fn merge_prefers_the_argument_on_conflicting_paths() {
        let mut base = transformed_at("/a", "migration");
        base.merge(transformed_at("/untouched", "migration"));

        let mut overlay = ProvenanceMap::default();
        overlay.responsible.insert(
            "/a".to_string(),
            Provenance::EnvVar {
                name: "MY_VAR".to_string(),
            },
        );
        overlay.requested.insert("/a".to_string());

        base.merge(overlay);

        assert_eq!(
            base.lookup("/a"),
            Some(&Provenance::EnvVar {
                name: "MY_VAR".to_string()
            }),
            "injection is more specific than a transform and should win"
        );
        assert_eq!(
            base.lookup("/untouched"),
            Some(&Provenance::Transformed {
                name: "migration".to_string()
            }),
        );
    }
}
