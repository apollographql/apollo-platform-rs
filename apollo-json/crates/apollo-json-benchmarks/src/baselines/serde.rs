//! Plain `serde_json` baseline — the reference owned-DOM stack.
//!
//! Runs without `preserve_order` (enabling it would flip `serde_json::Map`
//! for every crate in a workspace-wide build via feature unification), so
//! its object type is a `BTreeMap` and serialized key order is
//! alphabetical, not insertion order. Like simd-json, it can never meet the
//! byte-identical serialization bar as-is; it is a speed and memory
//! baseline.

use serde_json::Value;

use super::{Baseline, MUTATED, PathSeg, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct SerdeJson;

fn navigate<'a>(doc: &'a Value, path: &[PathSeg]) -> &'a Value {
    path.iter().fold(doc, |value, seg| match (value, seg) {
        (Value::Object(map), PathSeg::Key(key)) => map.get(key.as_str()).expect("path resolves"),
        (Value::Array(items), PathSeg::Index(index)) => &items[*index],
        _ => panic!("path traverses a scalar"),
    })
}

fn merge_value(target: &mut Value, chunk: Value) {
    match (target, chunk) {
        (Value::Object(t), Value::Object(c)) => {
            for (k, v) in c {
                match t.get_mut(&k) {
                    Some(tv) => merge_value(tv, v),
                    None => {
                        t.insert(k, v);
                    }
                }
            }
        }
        (Value::Array(t), Value::Array(c)) => {
            for (i, v) in c.into_iter().enumerate() {
                if i < t.len() {
                    merge_value(&mut t[i], v);
                } else {
                    t.push(v);
                }
            }
        }
        (t, c) => *t = c,
    }
}

fn from_legacy_value(legacy: &serde_json_bytes::Value) -> Value {
    match legacy {
        serde_json_bytes::Value::Null => Value::Null,
        serde_json_bytes::Value::Bool(b) => Value::Bool(*b),
        serde_json_bytes::Value::Number(n) => Value::Number(n.clone()),
        serde_json_bytes::Value::String(s) => Value::String(s.as_str().to_owned()),
        serde_json_bytes::Value::Array(items) => {
            Value::Array(items.iter().map(from_legacy_value).collect())
        }
        serde_json_bytes::Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.as_str().to_owned(), from_legacy_value(v)))
                .collect(),
        ),
    }
}

impl Baseline for SerdeJson {
    const NAME: &'static str = "serde_json";

    type Doc = Value;

    fn parse(input: Vec<u8>) -> Value {
        serde_json::from_slice(&input).expect("fixture must parse")
    }

    fn serialize(doc: &Value) -> Vec<u8> {
        serde_json::to_vec(doc).expect("serialization cannot fail")
    }

    fn sparse_mutate(doc: &mut Value) {
        if let Value::Object(map) = doc {
            map.insert(TRACE_KEY.to_owned(), Value::String(MUTATED.into()));
        }
        let mut remaining = SPARSE_MUTATION_COUNT;
        let mut stack = vec![&mut *doc];
        while let Some(value) = stack.pop() {
            if remaining == 0 {
                break;
            }
            match value {
                Value::String(s) if s != MUTATED => {
                    *value = Value::String(MUTATED.into());
                    remaining -= 1;
                }
                Value::Object(map) => stack.extend(map.values_mut()),
                Value::Array(items) => stack.extend(items.iter_mut()),
                _ => {}
            }
        }
    }

    fn merge(chunks: Vec<Value>) -> Value {
        let mut chunks = chunks.into_iter();
        let mut acc = chunks.next().expect("at least one chunk");
        for chunk in chunks {
            merge_value(&mut acc, chunk);
        }
        acc
    }

    fn to_legacy(doc: &Value) -> serde_json_bytes::Value {
        // Deep clone plus the single-walk conversion the legacy type offers.
        doc.clone().into()
    }

    fn from_legacy(legacy: &serde_json_bytes::Value) -> Value {
        from_legacy_value(legacy)
    }

    fn read_field(doc: &Value, path: &[PathSeg]) -> String {
        let value = navigate(doc, path);
        match value {
            Value::String(s) => s.clone(),
            other => serde_json::to_string(other).expect("scalar serializes"),
        }
    }

    fn compose(cached: &[Value], fragments: &[(usize, Vec<PathSeg>)]) -> Value {
        let mut data = serde_json::Map::with_capacity(fragments.len());
        for (k, (doc, path)) in fragments.iter().enumerate() {
            // Deep copy: the by-value stack's isolation mechanism.
            data.insert(format!("f{k}"), navigate(&cached[*doc], path).clone());
        }
        let mut root = serde_json::Map::with_capacity(1);
        root.insert("data".to_owned(), Value::Object(data));
        Value::Object(root)
    }

    fn write_field(doc: &mut Value, path: &[PathSeg], new: &str) {
        let value = path.iter().fold(doc, |value, seg| match (value, seg) {
            (Value::Object(map), PathSeg::Key(key)) => {
                map.get_mut(key.as_str()).expect("path resolves")
            }
            (Value::Array(items), PathSeg::Index(index)) => &mut items[*index],
            _ => panic!("path traverses a scalar"),
        });
        *value = Value::String(new.into());
    }
}
