//! `serde_json_bytes` baseline — the router's JSON stack today.

use bytes::Bytes;
use serde_json_bytes::Value;

use super::{Baseline, MUTATED, PathSeg, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct SerdeJsonBytes;

fn merge_value(target: &mut Value, chunk: Value) {
    match (target, chunk) {
        (Value::Object(t), Value::Object(c)) => {
            for (k, v) in c {
                match t.get_mut(k.as_str()) {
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

impl Baseline for SerdeJsonBytes {
    const NAME: &'static str = "serde_json_bytes";

    type Doc = Value;

    fn parse(input: Vec<u8>) -> Value {
        // `from_bytes` is the router's parse path: string leaves borrow from
        // the input `Bytes`.
        Value::from_bytes(Bytes::from(input)).expect("fixture must parse")
    }

    fn serialize(doc: &Value) -> Vec<u8> {
        serde_json::to_vec(doc).expect("serialization cannot fail")
    }

    fn sparse_mutate(doc: &mut Value) {
        if let Value::Object(map) = doc {
            map.insert(TRACE_KEY, Value::String(MUTATED.into()));
        }
        let mut remaining = SPARSE_MUTATION_COUNT;
        let mut stack = vec![&mut *doc];
        while let Some(value) = stack.pop() {
            if remaining == 0 {
                break;
            }
            match value {
                Value::String(s) if s.as_str() != MUTATED => {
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

    fn to_legacy(doc: &Value) -> Value {
        doc.clone()
    }

    fn from_legacy(legacy: &Value) -> Value {
        legacy.clone()
    }

    fn read_field(doc: &Value, path: &[PathSeg]) -> String {
        let value = path.iter().fold(doc, |value, seg| match (value, seg) {
            (Value::Object(map), PathSeg::Key(key)) => {
                map.get(key.as_str()).expect("path resolves")
            }
            (Value::Array(items), PathSeg::Index(index)) => &items[*index],
            _ => panic!("path traverses a scalar"),
        });
        match value {
            Value::String(s) => s.as_str().to_owned(),
            other => serde_json::to_string(other).expect("scalar serializes"),
        }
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
