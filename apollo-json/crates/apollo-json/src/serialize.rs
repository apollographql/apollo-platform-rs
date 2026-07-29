//! Iterative serializer emitting untouched input spans verbatim.
//!
//! Strings and numbers parsed from input are written back byte-for-byte
//! (escapes and number formatting intact), so an unmodified document
//! round-trips byte-identically. Values introduced by mutation are escaped
//! with `serde_json`-compatible rules. Shared subtrees are expanded at every
//! reference; the walk uses an explicit stack, never recursion.

use crate::document::ValueRef;
use crate::node::Node;
use crate::text::escape_into;

struct Frame<'a> {
    value: ValueRef<'a>,
    next: usize,
}

pub(crate) fn serialize(root: ValueRef<'_>, capacity_hint: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(capacity_hint);
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut pending = Some(root);

    loop {
        if let Some(value) = pending.take() {
            match value.node() {
                Node::Null => out.extend_from_slice(b"null"),
                Node::Bool(true) => out.extend_from_slice(b"true"),
                Node::Bool(false) => out.extend_from_slice(b"false"),
                Node::Number(span) => out.extend_from_slice(span.slice(value.arena.input())),
                Node::OwnedNumber(text) => out.extend_from_slice(text.as_bytes()),
                Node::String { span, .. } => {
                    out.push(b'"');
                    out.extend_from_slice(span.slice(value.arena.input()));
                    out.push(b'"');
                }
                Node::OwnedString(text) => {
                    out.push(b'"');
                    escape_into(text, &mut out);
                    out.push(b'"');
                }
                Node::Array(items) => {
                    out.push(b'[');
                    if items.is_empty() {
                        out.push(b']');
                    } else {
                        stack.push(Frame { value, next: 0 });
                    }
                }
                Node::Object(entries) => {
                    out.push(b'{');
                    if entries.is_empty() {
                        out.push(b'}');
                    } else {
                        stack.push(Frame { value, next: 0 });
                    }
                }
            }
            continue;
        }

        let Some(frame) = stack.last_mut() else {
            return out;
        };
        match frame.value.node() {
            Node::Array(items) => {
                if frame.next == items.len() {
                    out.push(b']');
                    stack.pop();
                    continue;
                }
                if frame.next > 0 {
                    out.push(b',');
                }
                let child = items[frame.next];
                frame.next += 1;
                pending = Some(frame.value.deref_child(child));
            }
            Node::Object(entries) => {
                if frame.next == entries.len() {
                    out.push(b'}');
                    stack.pop();
                    continue;
                }
                if frame.next > 0 {
                    out.push(b',');
                }
                let value = frame.value;
                let (key, child) = &entries[frame.next];
                frame.next += 1;
                out.push(b'"');
                match key {
                    crate::node::Key::Span { span, .. } => {
                        out.extend_from_slice(span.slice(value.arena.input()));
                    }
                    crate::node::Key::Owned(text) => escape_into(text, &mut out),
                }
                out.extend_from_slice(b"\":");
                pending = Some(value.deref_child(*child));
            }
            _ => unreachable!("only containers are stacked"),
        }
    }
}
