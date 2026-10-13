//! Builds the configuration value from `saphyr`'s parse events, applying `serde_yaml`'s rules for
//! keys, documents and limits.

use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt;

use jsonschema::paths::Location;
use saphyr_parser::Event;
use saphyr_parser::Marker;
use saphyr_parser::Span;
use saphyr_parser::SpannedEventReceiver;
use saphyr_parser::Tag;
use serde_json::Map;
use serde_json::Number;
use serde_json::Value;

use super::ReadError;
use super::YamlReadError;
use super::scalar;
use super::scalar::NonFinite;
use super::scalar::Scalar;
use super::scalar::TagKind;

/// Collections may nest this deep, counting nesting reached through aliases.
const RECURSION_LIMIT: usize = 128;
/// Expanding aliases may cost this many times the first document's node events.
const REPETITION_FACTOR: usize = 100;

/// Builds the first document's value from parse events.
///
/// Feed it every event of the stream, then call [`ValueBuilder::finish`]. It borrows each event,
/// so the same parse can also feed another receiver.
pub(crate) struct ValueBuilder {
    stack: Vec<Frame>,
    anchors: HashMap<usize, Node>,
    root: Option<Node>,
    documents: usize,
    first_document: Span,
    second_document: Option<Span>,
    /// Node events in the first document, which the repetition limit is relative to.
    events: usize,
    /// Alias expansions so far. The aliases inside an expanded node count again each time.
    expansions: usize,
    /// Expansions past this exceed the repetition limit however long the document turns out to
    /// be, so building stops there instead of copying an exponential number of nodes.
    expansion_ceiling: usize,
    /// The first error, with the expansions made before it.
    error: Option<(YamlReadError, usize)>,
    conversion_error: Option<ReadError>,
}

/// A sequence or mapping whose end event has not arrived yet.
struct Frame {
    collection: Collection,
    start: Marker,
    anchor: usize,
    local_tag: Option<String>,
    /// Whether the collection is part of a mapping key. A key that is not a string is reported
    /// for the mapping, so values JSON cannot hold inside it are not reported.
    in_key: bool,
    /// How deep the collections inside it nest.
    height: usize,
    expansions: usize,
}

enum Collection {
    Sequence(Vec<Value>),
    Mapping {
        entries: Map<String, Value>,
        keys: HashSet<Key>,
        /// The key of the entry whose value comes next.
        entry: Option<Entry>,
    },
}

struct Entry {
    /// The property the value goes to, when the key is a string.
    name: Option<String>,
    /// How `serde_yaml`'s error paths name the entry: the key's text when it is a scalar.
    label: Option<String>,
}

/// A finished node, kept for its parent and for aliases to it.
#[derive(Clone)]
struct Node {
    /// Null for a value JSON cannot hold, which `non_finite` records instead.
    value: Value,
    non_finite: Option<NonFinite>,
    local_tag: Option<String>,
    /// How deep the collections in the node nest, itself included.
    height: usize,
    /// The alias expansions reading the node costs.
    expansions: usize,
    span: Span,
}

/// A mapping key, compared as `serde_yaml` compared them: after resolution, so `1` and `0x1` are
/// the same key, and with local tags, so `!x a` and `a` are not.
#[derive(PartialEq, Eq, Hash)]
enum Key {
    Null,
    Bool(bool),
    Number(Number),
    NonFinite(NonFinite),
    String(String),
    /// A sequence or mapping, by its JSON text. Object keys are sorted in it, so mappings
    /// compare regardless of entry order, as they did in `serde_yaml`.
    Collection(String),
    Tagged(String, Box<Key>),
}

impl From<Node> for Key {
    fn from(node: Node) -> Self {
        let key = match (node.value, node.non_finite) {
            (_, Some(non_finite)) => Key::NonFinite(non_finite),
            (Value::Null, None) => Key::Null,
            (Value::Bool(boolean), None) => Key::Bool(boolean),
            (Value::Number(number), None) => Key::Number(number),
            (Value::String(text), None) => Key::String(text),
            (collection, None) => Key::Collection(collection.to_string()),
        };
        match node.local_tag {
            Some(tag) => Key::Tagged(tag, Box::new(key)),
            None => key,
        }
    }
}

impl Key {
    /// The property this key names. A tagged string still names one.
    fn name(&self) -> Option<&str> {
        match self {
            Key::String(text) => Some(text),
            Key::Tagged(_, key) => key.name(),
            _ => None,
        }
    }
}

impl fmt::Display for Key {
    /// `serde_yaml`'s description of a duplicate key.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Null => write!(f, "duplicate entry with null key"),
            Key::Bool(boolean) => write!(f, "duplicate entry with key `{boolean}`"),
            Key::Number(number) => write!(f, "duplicate entry with key {number}"),
            Key::NonFinite(non_finite) => write!(f, "duplicate entry with key {non_finite}"),
            Key::String(text) => write!(f, "duplicate entry with key {text:?}"),
            Key::Collection(_) | Key::Tagged(..) => write!(f, "duplicate entry in YAML map"),
        }
    }
}

impl ValueBuilder {
    pub(crate) fn new(source: &str) -> Self {
        // A document has fewer than four node events per byte, so this bound is never below the
        // repetition limit.
        let most_events = source.len() * 4 + 4;
        Self {
            stack: Vec::new(),
            anchors: HashMap::new(),
            root: None,
            documents: 0,
            first_document: Span::default(),
            second_document: None,
            events: 0,
            expansions: 0,
            expansion_ceiling: most_events * REPETITION_FACTOR,
            error: None,
            conversion_error: None,
        }
    }

    /// The first document's value, or the first error `serde_yaml` would have reported for the
    /// stream. An empty stream, or a document that is only `null`, reads as an empty object.
    ///
    /// # Errors
    ///
    /// Problems `serde_yaml` found while reading come first, then a second document, then values
    /// JSON cannot hold.
    pub(crate) fn finish(self) -> Result<Value, ReadError> {
        let limit = self.events * REPETITION_FACTOR;
        let repetition =
            || YamlReadError::unlocated("repetition limit exceeded", self.first_document);
        if let Some((error, expansions)) = &self.error {
            return Err(ReadError::Yaml(if *expansions > limit {
                repetition()
            } else {
                error.clone()
            }));
        }
        if self.expansions > limit {
            return Err(ReadError::Yaml(repetition()));
        }
        if let Some(span) = self.second_document {
            return Err(ReadError::Yaml(YamlReadError::unlocated(
                "deserializing from YAML containing more than one document is not supported",
                span,
            )));
        }
        if let Some(error) = self.conversion_error {
            return Err(error);
        }
        Ok(match self.root {
            None
            | Some(Node {
                value: Value::Null,
                non_finite: None,
                local_tag: None,
                ..
            }) => Value::Object(Map::new()),
            Some(node) => node.value,
        })
    }

    /// Reads one event of the stream.
    pub(crate) fn read_event(&mut self, event: &Event<'_>, span: Span) {
        match event {
            Event::DocumentStart(_) => {
                self.documents += 1;
                match self.documents {
                    1 => self.first_document.start = span.start,
                    2 => self.second_document = Some(span),
                    _ => {}
                }
                return;
            }
            Event::DocumentEnd if self.documents == 1 => {
                self.first_document.end = span.end;
                return;
            }
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => return,
            _ if self.documents > 1 => return,
            _ => self.events += 1,
        }
        // The first error is final, and later events could be expensive to build.
        if self.error.is_some() {
            return;
        }
        match event {
            Event::Scalar(text, style, anchor, tag) => {
                self.scalar(text, *style, *anchor, tag.as_deref(), span)
            }
            Event::Alias(id) => self.alias(*id, span),
            Event::SequenceStart(anchor, tag) => self.open(
                Collection::Sequence(Vec::new()),
                *anchor,
                tag.as_deref(),
                span,
            ),
            Event::MappingStart(anchor, tag) => {
                let mapping = Collection::Mapping {
                    entries: Map::new(),
                    keys: HashSet::new(),
                    entry: None,
                };
                self.open(mapping, *anchor, tag.as_deref(), span)
            }
            Event::SequenceEnd | Event::MappingEnd => self.close(span),
            Event::Nothing
            | Event::StreamStart
            | Event::StreamEnd
            | Event::DocumentStart(_)
            | Event::DocumentEnd => {}
        }
    }

    fn scalar(
        &mut self,
        text: &str,
        style: saphyr_parser::ScalarStyle,
        anchor: usize,
        tag: Option<&Tag>,
        span: Span,
    ) {
        let tag = tag.map(TagKind::of);
        let resolved = match scalar::resolve(text, style, tag.as_ref()) {
            Ok(resolved) => resolved,
            Err(message) => return self.fail(message, span.start, span),
        };
        let mut non_finite = None;
        let value = match resolved {
            Scalar::Null => Value::Null,
            Scalar::Bool(boolean) => Value::Bool(boolean),
            Scalar::Number(number) => Value::Number(number),
            Scalar::NonFinite(found) => {
                if !self.in_key() {
                    self.conversion_failed(ReadError::NonFinite);
                }
                non_finite = Some(found);
                Value::Null
            }
            Scalar::String => Value::String(text.to_owned()),
        };
        let node = Node {
            value,
            non_finite,
            local_tag: local_tag(tag),
            height: 0,
            expansions: 0,
            span,
        };
        self.add(node, anchor, Some(text));
    }

    fn alias(&mut self, id: usize, span: Span) {
        let Some(anchored) = self.anchors.get(&id) else {
            // `saphyr` refuses undefined aliases, so this one is inside the node it refers to.
            return self.error_once(YamlReadError::located(
                "recursion limit exceeded",
                span.start,
                span,
            ));
        };
        let expansions = anchored.expansions + 1;
        self.expansions += expansions;
        if self.expansions > self.expansion_ceiling {
            return self.error_once(YamlReadError::unlocated("repetition limit exceeded", span));
        }
        if self.stack.len() + anchored.height > RECURSION_LIMIT {
            return self.error_once(YamlReadError::located(
                "recursion limit exceeded",
                span.start,
                span,
            ));
        }
        let node = Node {
            expansions,
            span,
            ..anchored.clone()
        };
        self.add(node, 0, None);
    }

    fn open(&mut self, collection: Collection, anchor: usize, tag: Option<&Tag>, span: Span) {
        if self.stack.len() >= RECURSION_LIMIT {
            return self.error_once(YamlReadError::located(
                "recursion limit exceeded",
                span.start,
                span,
            ));
        }
        let frame = Frame {
            collection,
            start: span.start,
            anchor,
            local_tag: local_tag(tag.map(TagKind::of)),
            in_key: self.in_key(),
            height: 0,
            expansions: 0,
        };
        self.stack.push(frame);
    }

    fn close(&mut self, span: Span) {
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let value = match frame.collection {
            Collection::Sequence(items) => Value::Array(items),
            Collection::Mapping { entries, .. } => Value::Object(entries),
        };
        let node = Node {
            value,
            non_finite: None,
            local_tag: frame.local_tag,
            height: frame.height + 1,
            expansions: frame.expansions,
            span: Span::new(frame.start, span.end),
        };
        self.add(node, frame.anchor, None);
    }

    /// Adds a finished node to its parent. `text` is the node's text when it is a scalar.
    fn add(&mut self, node: Node, anchor: usize, text: Option<&str>) {
        if anchor != 0 {
            self.anchors.insert(anchor, node.clone());
        }
        let Some(parent) = self.stack.last_mut() else {
            self.root = Some(node);
            return;
        };
        parent.height = parent.height.max(node.height);
        parent.expansions += node.expansions;
        match &mut parent.collection {
            Collection::Sequence(items) => items.push(node.value),
            Collection::Mapping { entries, entry, .. } => match entry.take() {
                Some(Entry {
                    name: Some(name), ..
                }) => {
                    entries.insert(name, node.value);
                }
                Some(Entry { name: None, .. }) => {}
                None => self.add_key(node, text),
            },
        }
    }

    /// Starts an entry of the innermost mapping with the key `node`.
    fn add_key(&mut self, node: Node, text: Option<&str>) {
        let key_span = node.span;
        let key = Key::from(node);
        let Some(Frame {
            collection: Collection::Mapping { keys, .. },
            start,
            in_key,
            ..
        }) = self.stack.last()
        else {
            return;
        };
        // `serde_yaml` refused a duplicate key before reading its value, and described the key
        // already there: `0.0` rather than `-0.0`.
        if let Some(existing) = keys.get(&key) {
            let message = existing.to_string();
            return self.fail(message, *start, key_span);
        }
        let name = key.name().map(str::to_owned);
        if name.is_none() && !in_key {
            self.conversion_failed(ReadError::NonStringKey);
        }
        let Some(Frame {
            collection: Collection::Mapping { keys, entry, .. },
            ..
        }) = self.stack.last_mut()
        else {
            return;
        };
        keys.insert(key);
        *entry = Some(Entry {
            name,
            label: text.map(str::to_owned),
        });
    }

    /// Whether the next node is part of a mapping key.
    fn in_key(&self) -> bool {
        self.stack.last().is_some_and(|frame| {
            frame.in_key || matches!(frame.collection, Collection::Mapping { entry: None, .. })
        })
    }

    /// Records an error at `at`, prefixed with the path to the next node as `serde_yaml` wrote
    /// it, such as `list[0].name`.
    fn fail(&mut self, message: impl fmt::Display, at: Marker, span: Span) {
        let mut path = String::from(".");
        for frame in &self.stack {
            match &frame.collection {
                Collection::Sequence(items) => path = format!("{path}[{}]", items.len()),
                Collection::Mapping {
                    entry: Some(entry), ..
                } => {
                    let label = entry.label.as_deref().unwrap_or("?");
                    path = match path.as_str() {
                        "." => label.to_owned(),
                        _ => format!("{path}.{label}"),
                    };
                }
                Collection::Mapping { entry: None, .. } => {}
            }
        }
        let message = match path.as_str() {
            "." => message.to_string(),
            _ => format!("{path}: {message}"),
        };
        self.error_once(YamlReadError::located(message, at, span));
    }

    fn error_once(&mut self, error: YamlReadError) {
        if self.error.is_none() {
            self.error = Some((error, self.expansions));
        }
    }

    /// Records a value JSON cannot hold at the location of the next node, unless an earlier one
    /// was found.
    fn conversion_failed(&mut self, error: fn(Location) -> ReadError) {
        if self.conversion_error.is_some() {
            return;
        }
        let mut location = Location::new();
        for frame in &self.stack {
            location = match &frame.collection {
                Collection::Sequence(items) => location.join(items.len()),
                Collection::Mapping {
                    entry:
                        Some(Entry {
                            name: Some(name), ..
                        }),
                    ..
                } => location.join(name.as_str()),
                Collection::Mapping { .. } => location,
            };
        }
        self.conversion_error = Some(error(location));
    }
}

impl<'input> SpannedEventReceiver<'input> for ValueBuilder {
    fn on_event(&mut self, event: Event<'input>, span: Span) {
        self.read_event(&event, span);
    }
}

fn local_tag(tag: Option<TagKind>) -> Option<String> {
    match tag {
        Some(TagKind::Local(tag)) => Some(tag),
        _ => None,
    }
}
