//! Raw `simd-json` baseline (owned DOM).

use simd_json::OwnedValue;
use simd_json::prelude::*;

use super::{Baseline, MUTATED, PathSeg, SPARSE_MUTATION_COUNT, TRACE_KEY};

pub struct SimdJson;

fn merge_value(target: &mut OwnedValue, chunk: OwnedValue) {
    match (target, chunk) {
        (OwnedValue::Object(t), OwnedValue::Object(c)) => {
            for (k, v) in *c {
                match t.get_mut(k.as_str()) {
                    Some(tv) => merge_value(tv, v),
                    None => {
                        t.insert(k, v);
                    }
                }
            }
        }
        (OwnedValue::Array(t), OwnedValue::Array(c)) => {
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

impl Baseline for SimdJson {
    const NAME: &'static str = "simd_json";

    type Doc = OwnedValue;

    fn parse(mut input: Vec<u8>) -> OwnedValue {
        // simd-json parses in place, which is why `Baseline::parse` takes the
        // buffer by value.
        simd_json::to_owned_value(&mut input).expect("fixture must parse")
    }

    fn serialize(doc: &OwnedValue) -> Vec<u8> {
        let mut out = Vec::with_capacity(4096);
        doc.write(&mut out).expect("serialization cannot fail");
        out
    }

    fn sparse_mutate(doc: &mut OwnedValue) {
        if let OwnedValue::Object(map) = doc {
            map.insert(TRACE_KEY.into(), OwnedValue::String(MUTATED.into()));
        }
        let mut remaining = SPARSE_MUTATION_COUNT;
        let mut stack = vec![&mut *doc];
        while let Some(value) = stack.pop() {
            if remaining == 0 {
                break;
            }
            match value {
                OwnedValue::String(s) if s != MUTATED => {
                    MUTATED.clone_into(s);
                    remaining -= 1;
                }
                OwnedValue::Object(map) => stack.extend(map.values_mut()),
                OwnedValue::Array(items) => stack.extend(items.iter_mut()),
                _ => {}
            }
        }
    }

    fn merge(chunks: Vec<OwnedValue>) -> OwnedValue {
        let mut chunks = chunks.into_iter();
        let mut acc = chunks.next().expect("at least one chunk");
        for chunk in chunks {
            merge_value(&mut acc, chunk);
        }
        acc
    }

    fn to_legacy(doc: &OwnedValue) -> serde_json_bytes::Value {
        serde_json_bytes::to_value(doc).expect("conversion cannot fail")
    }

    fn from_legacy(legacy: &serde_json_bytes::Value) -> OwnedValue {
        simd_json::serde::to_owned_value(legacy).expect("conversion cannot fail")
    }

    fn read_field(doc: &OwnedValue, path: &[PathSeg]) -> String {
        let value = path.iter().fold(doc, |value, seg| match (value, seg) {
            (OwnedValue::Object(map), PathSeg::Key(key)) => {
                map.get(key.as_str()).expect("path resolves")
            }
            (OwnedValue::Array(items), PathSeg::Index(index)) => &items[*index],
            _ => panic!("path traverses a scalar"),
        });
        match value {
            OwnedValue::String(s) => s.clone(),
            other => other.encode(),
        }
    }

    fn compose(cached: &[OwnedValue], fragments: &[(usize, Vec<PathSeg>)]) -> OwnedValue {
        let mut data = simd_json::owned::Object::with_capacity(fragments.len());
        for (k, (doc, path)) in fragments.iter().enumerate() {
            let fragment = path
                .iter()
                .fold(&cached[*doc], |value, seg| match (value, seg) {
                    (OwnedValue::Object(map), PathSeg::Key(key)) => {
                        map.get(key.as_str()).expect("path resolves")
                    }
                    (OwnedValue::Array(items), PathSeg::Index(index)) => &items[*index],
                    _ => panic!("path traverses a scalar"),
                });
            // Deep copy: the by-value stack's isolation mechanism.
            data.insert(format!("f{k}"), fragment.clone());
        }
        let mut root = simd_json::owned::Object::with_capacity(1);
        root.insert("data".into(), OwnedValue::Object(Box::new(data)));
        OwnedValue::Object(Box::new(root))
    }

    fn write_field(doc: &mut OwnedValue, path: &[PathSeg], new: &str) {
        let value = path.iter().fold(doc, |value, seg| match (value, seg) {
            (OwnedValue::Object(map), PathSeg::Key(key)) => {
                map.get_mut(key.as_str()).expect("path resolves")
            }
            (OwnedValue::Array(items), PathSeg::Index(index)) => &mut items[*index],
            _ => panic!("path traverses a scalar"),
        });
        *value = OwnedValue::String(new.into());
    }
}
