//! Raw `sonic-rs` baseline.

use sonic_rs::{JsonValueMutTrait, JsonValueTrait, Value};

use super::{Baseline, MUTATED, PathSeg, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct SonicRs;

fn merge_value(target: &mut Value, mut chunk: Value) {
    if target.is_object() && chunk.is_object() {
        let t = target.as_object_mut().expect("checked object");
        // `Object` has no owned iterator, so values are moved out with
        // `mem::take`, leaving nulls behind in the drained chunk.
        for (k, v) in chunk.as_object_mut().expect("checked object").iter_mut() {
            let v = std::mem::take(v);
            match t.get_mut(&k) {
                Some(tv) => merge_value(tv, v),
                None => {
                    t.insert(k, v);
                }
            }
        }
    } else if target.is_array() && chunk.is_array() {
        let t = target.as_array_mut().expect("checked array");
        for (i, v) in chunk
            .as_array_mut()
            .expect("checked array")
            .iter_mut()
            .enumerate()
        {
            let v = std::mem::take(v);
            if i < t.len() {
                merge_value(&mut t[i], v);
            } else {
                t.push(v);
            }
        }
    } else {
        *target = chunk;
    }
}

impl Baseline for SonicRs {
    const NAME: &'static str = "sonic_rs";

    type Doc = Value;

    fn parse(input: Vec<u8>) -> Value {
        sonic_rs::from_slice(&input).expect("fixture must parse")
    }

    fn serialize(doc: &Value) -> Vec<u8> {
        sonic_rs::to_vec(doc).expect("serialization cannot fail")
    }

    fn sparse_mutate(doc: &mut Value) {
        if let Some(map) = doc.as_object_mut() {
            map.insert(TRACE_KEY, Value::from(MUTATED));
        }
        let mut remaining = SPARSE_MUTATION_COUNT;
        let mut stack = vec![&mut *doc];
        while let Some(value) = stack.pop() {
            if remaining == 0 {
                break;
            }
            if value.is_str() {
                if value.as_str() != Some(MUTATED) {
                    *value = Value::from(MUTATED);
                    remaining -= 1;
                }
            } else if value.is_object() {
                let map = value.as_object_mut().expect("checked object");
                stack.extend(map.iter_mut().map(|(_, v)| v));
            } else if value.is_array() {
                let items = value.as_array_mut().expect("checked array");
                stack.extend(items.iter_mut());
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
        serde_json_bytes::to_value(doc).expect("conversion cannot fail")
    }

    fn from_legacy(legacy: &serde_json_bytes::Value) -> Value {
        sonic_rs::to_value(legacy).expect("conversion cannot fail")
    }

    fn read_field(doc: &Value, path: &[PathSeg]) -> String {
        let value = path.iter().fold(doc, |value, seg| {
            match seg {
                PathSeg::Key(key) => value.get(key.as_str()),
                PathSeg::Index(index) => value.get(*index),
            }
            .expect("path resolves")
        });
        match value.as_str() {
            Some(s) => s.to_owned(),
            None => sonic_rs::to_string(value).expect("scalar serializes"),
        }
    }

    fn compose(cached: &[Value], fragments: &[(usize, Vec<PathSeg>)]) -> Value {
        let mut data = sonic_rs::Object::with_capacity(fragments.len());
        for (k, (doc, path)) in fragments.iter().enumerate() {
            let fragment = path
                .iter()
                .try_fold(&cached[*doc], |value, seg| match seg {
                    PathSeg::Key(key) => value.get(key.as_str()),
                    PathSeg::Index(index) => value.get(*index),
                })
                .expect("path resolves");
            // Cloning an arena node is a reference-counted handle — sonic's
            // own sharing mechanism; its copy costs surface on mutation.
            data.insert(&format!("f{k}"), fragment.clone());
        }
        let mut root = sonic_rs::Object::with_capacity(1);
        root.insert(&"data", Value::from(data));
        Value::from(root)
    }

    fn write_field(doc: &mut Value, path: &[PathSeg], new: &str) {
        let value = path.iter().fold(doc, |value, seg| {
            match seg {
                PathSeg::Key(key) => value.get_mut(key.as_str()),
                PathSeg::Index(index) => value.get_mut(*index),
            }
            .expect("path resolves")
        });
        *value = Value::from(new);
    }
}
