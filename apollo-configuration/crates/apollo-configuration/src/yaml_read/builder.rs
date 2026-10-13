//! Builds the configuration value from `saphyr`'s parse events, applying `serde_yaml`'s rules for
//! keys and paths.

use std::collections::HashMap;
use std::fmt;

use jsonschema::paths::Location;
use saphyr_parser::Event;
use saphyr_parser::Marker;
use saphyr_parser::Span;
use saphyr_parser::SpannedEventReceiver;
use saphyr_parser::Tag;
use serde_json::Map;
use serde_json::Value;

use super::ReadError;
use super::YamlReadError;
use super::scalar;
use super::scalar::Scalar;
use super::scalar::TagKind;

/// Builds the first document's value from parse events.
///
/// Feed it every event of the stream, then call [`ValueBuilder::finish`]. It borrows each event,
/// so the same parse can also feed another receiver.
pub(crate) struct ValueBuilder {
    stack: Vec<Frame>,
    anchors: HashMap<usize, Value>,
    root: Option<Value>,
    documents: usize,
    error: Option<YamlReadError>,
    conversion_error: Option<ReadError>,
}

/// A sequence or mapping whose end event has not arrived yet.
struct Frame {
    collection: Collection,
    anchor: usize,
    /// Whether the collection is part of a mapping key. A key that is not a string is reported
    /// for the mapping, so values JSON cannot hold inside it are not reported.
    in_key: bool,
}

enum Collection {
    Sequence(Vec<Value>),
    Mapping {
        entries: Map<String, Value>,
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

impl ValueBuilder {
    pub(crate) fn new() -> Self {
        Self {
            stack: Vec::new(),
            anchors: HashMap::new(),
            root: None,
            documents: 0,
            error: None,
            conversion_error: None,
        }
    }

    /// The first document's value, or the first error `serde_yaml` would have reported for it.
    /// An empty stream, or a document that is only `null`, reads as an empty object.
    ///
    /// # Errors
    ///
    /// Problems `serde_yaml` found while reading come first, then values JSON cannot hold.
    pub(crate) fn finish(self) -> Result<Value, ReadError> {
        if let Some(error) = self.error {
            return Err(ReadError::Yaml(error));
        }
        if let Some(error) = self.conversion_error {
            return Err(error);
        }
        Ok(match self.root {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(value) => value,
        })
    }

    /// Reads one event of the stream.
    pub(crate) fn read_event(&mut self, event: &Event<'_>, span: Span) {
        match event {
            Event::DocumentStart(_) => {
                self.documents += 1;
                return;
            }
            Event::Nothing | Event::StreamStart | Event::StreamEnd | Event::DocumentEnd => return,
            _ if self.documents > 1 => return,
            _ => {}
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
            Event::SequenceStart(anchor, _) => self.open(Collection::Sequence(Vec::new()), *anchor),
            Event::MappingStart(anchor, _) => {
                let mapping = Collection::Mapping {
                    entries: Map::new(),
                    entry: None,
                };
                self.open(mapping, *anchor)
            }
            Event::SequenceEnd | Event::MappingEnd => self.close(),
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
        let value = match resolved {
            Scalar::Null => Value::Null,
            Scalar::Bool(boolean) => Value::Bool(boolean),
            Scalar::Number(number) => Value::Number(number),
            Scalar::NonFinite(_) => {
                if !self.in_key() {
                    self.conversion_failed(ReadError::NonFinite);
                }
                Value::Null
            }
            Scalar::String => Value::String(text.to_owned()),
        };
        self.add(value, anchor, Some(text));
    }

    fn alias(&mut self, id: usize, span: Span) {
        let Some(anchored) = self.anchors.get(&id) else {
            // `saphyr` refuses undefined aliases, so this one is inside the node it refers to.
            self.error_once(YamlReadError::located(
                "recursion limit exceeded",
                span.start,
                span,
            ));
            return;
        };
        self.add(anchored.clone(), 0, None);
    }

    fn open(&mut self, collection: Collection, anchor: usize) {
        let frame = Frame {
            collection,
            anchor,
            in_key: self.in_key(),
        };
        self.stack.push(frame);
    }

    fn close(&mut self) {
        let Some(frame) = self.stack.pop() else {
            return;
        };
        let value = match frame.collection {
            Collection::Sequence(items) => Value::Array(items),
            Collection::Mapping { entries, .. } => Value::Object(entries),
        };
        self.add(value, frame.anchor, None);
    }

    /// Adds a finished node's value to its parent. `text` is the node's text when it is a scalar.
    fn add(&mut self, value: Value, anchor: usize, text: Option<&str>) {
        if anchor != 0 {
            self.anchors.insert(anchor, value.clone());
        }
        let Some(parent) = self.stack.last_mut() else {
            self.root = Some(value);
            return;
        };
        match &mut parent.collection {
            Collection::Sequence(items) => items.push(value),
            Collection::Mapping { entries, entry } => match entry.take() {
                Some(Entry {
                    name: Some(name), ..
                }) => {
                    entries.insert(name, value);
                }
                Some(Entry { name: None, .. }) => {}
                None => self.add_key(value, text),
            },
        }
    }

    /// Starts an entry of the innermost mapping with the key `key`. A tagged string still names
    /// a property.
    fn add_key(&mut self, key: Value, text: Option<&str>) {
        let name = match key {
            Value::String(name) => Some(name),
            _ => None,
        };
        let in_key = self.stack.last().is_some_and(|frame| frame.in_key);
        if name.is_none() && !in_key {
            self.conversion_failed(ReadError::NonStringKey);
        }
        if let Some(Frame {
            collection: Collection::Mapping { entry, .. },
            ..
        }) = self.stack.last_mut()
        {
            *entry = Some(Entry {
                name,
                label: text.map(str::to_owned),
            });
        }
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
        self.error.get_or_insert(error);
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
