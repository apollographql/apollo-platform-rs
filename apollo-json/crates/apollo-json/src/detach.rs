//! Deep copy of a subtree into a fresh, minimal arena.
//!
//! Detaching severs the pin on the source arena: the copy retains only its
//! own bytes. Spans are copied verbatim into the new arena's input buffer, so
//! a detached document serializes byte-identically to the source subtree.
//! Shared references are expanded into copies. The walk is iterative.

use std::sync::Arc;

use crate::arena::Arena;
use crate::document::{Document, ValueRef};
use crate::node::{Child, Entry, Key, Node, Span};

enum Task<'a> {
    Enter(ValueRef<'a>),
    /// Assemble a container from the last `len` completed children.
    Exit(ValueRef<'a>, usize),
}

pub(crate) fn detach(root: ValueRef<'_>) -> Document {
    let mut input: Vec<u8> = Vec::new();
    let mut arena = Arena::new(Box::default(), 8);
    let mut tasks: Vec<Task<'_>> = vec![Task::Enter(root)];
    let mut done: Vec<Child> = Vec::new();

    while let Some(task) = tasks.pop() {
        match task {
            Task::Enter(value) => match value.node() {
                Node::Null => done.push(Child::local(arena.push_node(Node::Null))),
                Node::Bool(b) => done.push(Child::local(arena.push_node(Node::Bool(*b)))),
                Node::Number(span) => {
                    let span = copy_span(&mut input, span.slice(value.arena.input()));
                    done.push(Child::local(arena.push_node(Node::Number(span))));
                }
                Node::OwnedNumber(text) => {
                    done.push(Child::local(
                        arena.push_node(Node::OwnedNumber(text.clone())),
                    ));
                }
                Node::String { span, escaped } => {
                    let span = copy_span(&mut input, span.slice(value.arena.input()));
                    done.push(Child::local(arena.push_node(Node::String {
                        span,
                        escaped: *escaped,
                    })));
                }
                Node::OwnedString(text) => {
                    done.push(Child::local(
                        arena.push_node(Node::OwnedString(text.clone())),
                    ));
                }
                Node::Array(items) => {
                    tasks.push(Task::Exit(value, items.len()));
                    // Children complete in reverse task order; push reversed
                    // so `done` receives them in document order.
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
                let children: Vec<Child> = done.split_off(done.len() - len);
                let node = match value.node() {
                    Node::Array(_) => Node::Array(children),
                    Node::Object(entries) => {
                        let members: Vec<Entry> = entries
                            .iter()
                            .zip(children)
                            .map(|((key, _), child)| {
                                (copy_key(&mut input, value.arena.input(), key), child)
                            })
                            .collect();
                        Node::Object(members)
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
        .expect("detach copies exactly one root node");
    arena.set_input(input.into_boxed_slice());
    Document {
        arena: Arc::new(arena),
        root,
    }
}

fn copy_span(input: &mut Vec<u8>, bytes: &[u8]) -> Span {
    let start = u32::try_from(input.len()).expect("detached input within span range");
    input.extend_from_slice(bytes);
    Span {
        start,
        len: u32::try_from(bytes.len()).expect("detached input within span range"),
    }
}

fn copy_key(input: &mut Vec<u8>, source_input: &[u8], key: &Key) -> Key {
    match key {
        Key::Span { span, escaped } => Key::Span {
            span: copy_span(input, span.slice(source_input)),
            escaped: *escaped,
        },
        Key::Owned(text) => Key::Owned(text.clone()),
    }
}
