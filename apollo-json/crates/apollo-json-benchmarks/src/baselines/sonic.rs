//! Raw `sonic-rs` baseline.

use sonic_rs::{JsonValueMutTrait, JsonValueTrait, Value};

use super::{Baseline, MUTATED, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct SonicRs;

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

    fn merge(target: &mut Value, mut chunk: Value) {
        if target.is_object() && chunk.is_object() {
            let t = target.as_object_mut().expect("checked object");
            // `Object` has no owned iterator, so values are moved out with
            // `mem::take`, leaving nulls behind in the drained chunk.
            for (k, v) in chunk.as_object_mut().expect("checked object").iter_mut() {
                let v = std::mem::take(v);
                match t.get_mut(&k) {
                    Some(tv) => Self::merge(tv, v),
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
                    Self::merge(&mut t[i], v);
                } else {
                    t.push(v);
                }
            }
        } else {
            *target = chunk;
        }
    }

    fn to_legacy(doc: &Value) -> serde_json_bytes::Value {
        serde_json_bytes::to_value(doc).expect("conversion cannot fail")
    }

    fn from_legacy(legacy: &serde_json_bytes::Value) -> Value {
        sonic_rs::to_value(legacy).expect("conversion cannot fail")
    }
}
