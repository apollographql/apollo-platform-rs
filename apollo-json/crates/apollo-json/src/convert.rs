//! Single-walk, iterative conversion to and from `serde_json_bytes::Value`.
//!
//! Both directions are one traversal without an intermediate byte buffer.
//! Numbers cross the boundary through their literal text: converting to the
//! legacy type parses integers as `i64`/`u64` and everything else as `f64`
//! (the `serde_json` reading); higher-precision literals lose the digits
//! `f64` cannot represent, and literals beyond `f64` range saturate — the
//! legacy type simply cannot represent either. Converting back formats
//! numbers the way `serde_json` prints them.

use std::sync::Arc;

use serde_json_bytes::{ByteString, Map, Value};

use crate::arena::Arena;
use crate::document::{Document, ValueRef};
use crate::node::{Child, Entry, Key, Node};

/// Converts a subtree to the legacy value type.
pub(crate) fn to_legacy(root: ValueRef<'_>) -> Value {
    enum Task<'a> {
        Enter(ValueRef<'a>),
        Exit(ValueRef<'a>, usize),
    }
    let mut tasks = vec![Task::Enter(root)];
    let mut done: Vec<Value> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Enter(value) => match value.node() {
                Node::Null => done.push(Value::Null),
                Node::Bool(b) => done.push(Value::Bool(*b)),
                Node::Number(_) | Node::OwnedNumber(_) => {
                    let raw = value.raw_number().expect("node is a number");
                    done.push(Value::Number(parse_number(raw)));
                }
                Node::String { .. } | Node::OwnedString(_) => {
                    let text = value.as_str().expect("node is a string");
                    done.push(Value::String(ByteString::from(text.into_owned())));
                }
                Node::Array(items) => {
                    tasks.push(Task::Exit(value, items.len()));
                    for &child in items.iter().rev() {
                        tasks.push(Task::Enter(value.deref_child(child)));
                    }
                }
                Node::Object(entries) => {
                    tasks.push(Task::Exit(value, entries.len()));
                    for (_, child) in entries.iter().rev() {
                        tasks.push(Task::Enter(value.deref_child(*child)));
                    }
                }
            },
            Task::Exit(value, len) => {
                let children = done.split_off(done.len() - len);
                match value.node() {
                    Node::Array(_) => done.push(Value::Array(children)),
                    Node::Object(entries) => {
                        let mut map = Map::with_capacity(len);
                        for ((key, _), child) in entries.iter().zip(children) {
                            let key = key.unescaped(value.arena.input());
                            map.insert(ByteString::from(key.into_owned()), child);
                        }
                        done.push(Value::Object(map));
                    }
                    _ => unreachable!("only containers exit"),
                }
            }
        }
    }
    done.pop().expect("conversion produces exactly one value")
}

/// Converts a legacy value into a document with a fresh arena.
pub(crate) fn from_legacy(root: &Value) -> Document {
    enum Task<'a> {
        Enter(&'a Value),
        Exit(&'a Value, usize),
    }
    let mut arena = Arena::new(Box::default(), 8);
    let mut tasks = vec![Task::Enter(root)];
    let mut done: Vec<Child> = Vec::new();
    while let Some(task) = tasks.pop() {
        match task {
            Task::Enter(value) => match value {
                Value::Null => done.push(Child::local(arena.push_node(Node::Null))),
                Value::Bool(b) => done.push(Child::local(arena.push_node(Node::Bool(*b)))),
                Value::Number(n) => done.push(Child::local(
                    arena.push_node(Node::OwnedNumber(n.to_string().into())),
                )),
                Value::String(s) => done.push(Child::local(
                    arena.push_node(Node::OwnedString(s.as_str().into())),
                )),
                Value::Array(items) => {
                    tasks.push(Task::Exit(value, items.len()));
                    for child in items.iter().rev() {
                        tasks.push(Task::Enter(child));
                    }
                }
                Value::Object(map) => {
                    tasks.push(Task::Exit(value, map.len()));
                    for (_, child) in map.iter().rev() {
                        tasks.push(Task::Enter(child));
                    }
                }
            },
            Task::Exit(value, len) => {
                let children = done.split_off(done.len() - len);
                let node = match value {
                    Value::Array(_) => Node::Array(children),
                    Value::Object(map) => {
                        let entries: Vec<Entry> = map
                            .iter()
                            .zip(children)
                            .map(|((key, _), child)| (Key::Owned(key.as_str().into()), child))
                            .collect();
                        Node::Object(entries)
                    }
                    _ => unreachable!("only containers exit"),
                };
                done.push(Child::local(arena.push_node(node)));
            }
        }
    }
    let root = done
        .pop()
        .and_then(Child::as_local)
        .expect("conversion produces exactly one root node");
    Document {
        arena: Arc::new(arena),
        root,
    }
}

/// Decodes a validated number literal the way `serde_json` would.
fn parse_number(raw: &str) -> serde_json::Number {
    if !raw.bytes().any(|b| matches!(b, b'.' | b'e' | b'E')) {
        if raw.starts_with('-') {
            if let Ok(i) = raw.parse::<i64>() {
                return i.into();
            }
        } else if let Ok(u) = raw.parse::<u64>() {
            return u.into();
        }
    }
    let mut f: f64 = raw.parse().expect("validated number literal");
    if !f.is_finite() {
        // The legacy type cannot represent out-of-range literals; saturate.
        f = f64::MAX.copysign(f);
    }
    serde_json::Number::from_f64(f).expect("finite by construction")
}
