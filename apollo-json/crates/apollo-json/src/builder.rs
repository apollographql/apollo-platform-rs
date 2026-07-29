//! Mutable document assembly.
//!
//! A [`DocumentBuilder`] owns its arena outright, so every mutation of a node
//! it owns is in place. Nodes still owned by other documents (adopted
//! subtrees, or the whole tree when the source document was shared) are
//! copied on write: only the nodes along the mutated path are copied into the
//! builder's arena, and siblings keep referencing the original arenas. This
//! makes mutation isolation structural — no shared document can ever observe
//! a builder's changes.

use std::sync::Arc;

use crate::arena::Arena;
use crate::document::{Document, NodeHandle};
use crate::error::JsonError;
use crate::node::{Child, Key, Node, NodeId};

/// One step of a mutation path.
#[derive(Clone, Copy, Debug)]
pub enum PathSegment<'a> {
    /// An object member key.
    Key(&'a str),
    /// An array element index.
    Index(usize),
}

/// A value to write into a document under construction.
pub enum NewValue {
    Null,
    Bool(bool),
    Int(i64),
    /// Formatted like `serde_json` formats floats.
    Float(f64),
    String(String),
    /// A subtree from another document, adopted by reference — the other
    /// document's arena stays alive, nothing is copied.
    Node(NodeHandle),
}

/// Container shape used by the merge to decide between descending and
/// replacing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Object,
    Array,
    Scalar,
}

fn shape_of(node: &Node) -> Shape {
    match node {
        Node::Object(_) => Shape::Object,
        Node::Array(_) => Shape::Array,
        _ => Shape::Scalar,
    }
}

/// A mutable document. Sealing produces an immutable, shareable
/// [`Document`].
///
/// # Example
/// ```
/// use apollo_json::{Document, DocumentBuilder, NewValue, PathSegment};
///
/// let doc = Document::parse(br#"{"a":1}"#.to_vec()).unwrap();
/// let mut builder = DocumentBuilder::from_document(doc);
/// builder
///     .set(&[PathSegment::Key("b")], NewValue::Int(2))
///     .unwrap();
/// assert_eq!(builder.seal().to_vec(), br#"{"a":1,"b":2}"#);
/// ```
pub struct DocumentBuilder {
    arena: Arena,
    root: Child,
}

impl DocumentBuilder {
    /// A builder holding an empty object.
    pub fn new() -> Self {
        let mut arena = Arena::new(Box::default(), 8);
        let root = arena.push_node(Node::Object(Vec::new()));
        DocumentBuilder {
            arena,
            root: Child::local(root),
        }
    }

    /// Opens a document for mutation.
    ///
    /// When `doc` holds the last reference to its arena, the builder takes
    /// the arena over and mutates in place. Otherwise mutations copy the
    /// touched path into a fresh arena and every other subtree is shared by
    /// reference — holders of the original document never observe changes.
    pub fn from_document(doc: Document) -> Self {
        let Document { arena, root } = doc;
        match Arc::try_unwrap(arena) {
            Ok(owned) => DocumentBuilder {
                arena: owned,
                root: Child::local(root),
            },
            Err(shared) => {
                let mut arena = Arena::new(Box::default(), 8);
                let root = arena.push_foreign(shared, root);
                DocumentBuilder { arena, root }
            }
        }
    }

    /// Freezes the builder into an immutable, shareable document.
    pub fn seal(self) -> Document {
        match self.root.as_local() {
            Some(id) => Document {
                arena: Arc::new(self.arena),
                root: id,
            },
            // Never mutated: the sealed document is the adopted one.
            None => {
                let fref = self
                    .arena
                    .foreign_ref(self.root.as_foreign().expect("root is foreign"));
                Document {
                    arena: Arc::clone(&fref.arena),
                    root: fref.node,
                }
            }
        }
    }

    /// Writes `value` at `path`, copying shared nodes along the path into the
    /// builder's arena (path copying) and mutating owned nodes in place.
    ///
    /// An empty path replaces the root. Missing intermediate object keys are
    /// created as empty objects; a missing final key is appended; a final
    /// index equal to the array length appends.
    ///
    /// # Errors
    /// [`JsonError::PathNotFound`] when a segment traverses a scalar, an
    /// intermediate index is out of range, or the final segment indexes past
    /// the end of an array.
    ///
    /// # Panics
    /// Panics when given a non-finite [`NewValue::Float`].
    pub fn set(&mut self, path: &[PathSegment<'_>], value: NewValue) -> Result<(), JsonError> {
        let Some((last, parents)) = path.split_last() else {
            self.root = self.new_child(value);
            return Ok(());
        };
        let mut cur = self.localize_root();
        for (i, seg) in parents.iter().enumerate() {
            cur = self.descend(cur, seg, i)?;
        }
        let child = self.new_child(value);
        match *last {
            PathSegment::Key(key) => match self.find_member(cur, key) {
                Some(j) => self.set_object_child(cur, j, child),
                None => {
                    let Node::Object(entries) = self.arena.node_mut(cur) else {
                        return Err(JsonError::PathNotFound {
                            segment: path.len() - 1,
                        });
                    };
                    entries.push((Key::Owned(key.into()), child));
                }
            },
            PathSegment::Index(index) => {
                let Node::Array(items) = self.arena.node_mut(cur) else {
                    return Err(JsonError::PathNotFound {
                        segment: path.len() - 1,
                    });
                };
                if index < items.len() {
                    items[index] = child;
                } else if index == items.len() {
                    items.push(child);
                } else {
                    return Err(JsonError::PathNotFound {
                        segment: path.len() - 1,
                    });
                }
            }
        }
        Ok(())
    }

    /// Deep-merges `other` into this document: object keys union recursively,
    /// array elements merge index-wise (extras appended), scalars and
    /// mismatched shapes replace. Subtrees taken from `other` are adopted by
    /// reference, never copied.
    pub fn merge(&mut self, other: &Document) {
        let src = Arc::clone(&other.arena);
        let src_shape = shape_of(src.node(other.root));
        let root_shape = self.child_shape(self.root);
        if src_shape == Shape::Scalar || src_shape != root_shape {
            self.root = self.arena.push_foreign(src, other.root);
            return;
        }
        let root = self.localize_root();
        let mut stack: Vec<(NodeId, Arc<Arena>, NodeId)> = vec![(root, src, other.root)];
        while let Some((target, src, source)) = stack.pop() {
            match src.node(source) {
                Node::Object(src_entries) => {
                    for (key, schild) in src_entries {
                        let (sowner, snode) = src.resolve_owner(*schild);
                        let key_text = key.unescaped(src.input());
                        match self.find_member(target, &key_text) {
                            Some(j) => {
                                let tchild = self.object_child(target, j);
                                self.merge_slot(tchild, sowner, snode, &mut stack, |b, c| {
                                    b.set_object_child(target, j, c)
                                });
                            }
                            None => {
                                let adopted = self.arena.push_foreign(sowner, snode);
                                let Node::Object(entries) = self.arena.node_mut(target) else {
                                    unreachable!("merge targets objects with objects");
                                };
                                entries.push((Key::Owned(key_text.into()), adopted));
                            }
                        }
                    }
                }
                Node::Array(src_items) => {
                    for (i, schild) in src_items.iter().enumerate() {
                        let (sowner, snode) = src.resolve_owner(*schild);
                        if i < self.array_len(target) {
                            let tchild = self.array_child(target, i);
                            self.merge_slot(tchild, sowner, snode, &mut stack, |b, c| {
                                b.set_array_child(target, i, c);
                            });
                        } else {
                            let adopted = self.arena.push_foreign(sowner, snode);
                            let Node::Array(items) = self.arena.node_mut(target) else {
                                unreachable!("merge targets arrays with arrays");
                            };
                            items.push(adopted);
                        }
                    }
                }
                _ => unreachable!("only containers are stacked"),
            }
        }
    }

    /// Merges one source child into one target slot: descend when both sides
    /// are the same container shape, replace (by reference) otherwise.
    fn merge_slot(
        &mut self,
        tchild: Child,
        sowner: Arc<Arena>,
        snode: NodeId,
        stack: &mut Vec<(NodeId, Arc<Arena>, NodeId)>,
        write: impl FnOnce(&mut Self, Child),
    ) {
        let sshape = shape_of(sowner.node(snode));
        if sshape != Shape::Scalar && sshape == self.child_shape(tchild) {
            let tlocal = self.localize_child(tchild);
            write(self, Child::local(tlocal));
            stack.push((tlocal, sowner, snode));
        } else {
            let adopted = self.arena.push_foreign(sowner, snode);
            write(self, adopted);
        }
    }

    /// Resolves an intermediate path segment, localizing the child so the
    /// next step can mutate it. A key missing from an object is created as an
    /// empty object.
    fn descend(
        &mut self,
        cur: NodeId,
        seg: &PathSegment<'_>,
        index: usize,
    ) -> Result<NodeId, JsonError> {
        let child = match seg {
            PathSegment::Key(key) => match self.arena.node(cur) {
                Node::Object(_) => match self.find_member(cur, key) {
                    Some(j) => self.object_child(cur, j),
                    None => {
                        let id = self.arena.push_node(Node::Object(Vec::new()));
                        let Node::Object(entries) = self.arena.node_mut(cur) else {
                            unreachable!("matched an object above");
                        };
                        entries.push((Key::Owned((*key).into()), Child::local(id)));
                        return Ok(id);
                    }
                },
                _ => return Err(JsonError::PathNotFound { segment: index }),
            },
            PathSegment::Index(i) => match self.arena.node(cur) {
                Node::Array(items) => items
                    .get(*i)
                    .copied()
                    .ok_or(JsonError::PathNotFound { segment: index })?,
                _ => return Err(JsonError::PathNotFound { segment: index }),
            },
        };
        let local = self.localize_child(child);
        match seg {
            PathSegment::Key(key) => {
                let j = self.find_member(cur, key).expect("member found above");
                self.set_object_child(cur, j, Child::local(local));
            }
            PathSegment::Index(i) => self.set_array_child(cur, *i, Child::local(local)),
        }
        Ok(local)
    }

    /// Ensures the root is a node in the builder's arena.
    fn localize_root(&mut self) -> NodeId {
        let id = self.localize_child(self.root);
        self.root = Child::local(id);
        id
    }

    /// Ensures a child is a node in the builder's arena, shallow-copying a
    /// foreign node: its own structure is copied, its children become
    /// references into the source arena (path copying, one level at a time).
    fn localize_child(&mut self, child: Child) -> NodeId {
        if let Some(id) = child.as_local() {
            return id;
        }
        let fref = self
            .arena
            .foreign_ref(child.as_foreign().expect("child is foreign"));
        let (src, node) = (Arc::clone(&fref.arena), fref.node);
        let copied = match src.node(node) {
            Node::Null => Node::Null,
            Node::Bool(b) => Node::Bool(*b),
            Node::Number(span) => Node::OwnedNumber(raw_str(&src, *span).into()),
            Node::OwnedNumber(text) => Node::OwnedNumber(text.clone()),
            Node::String {
                span,
                escaped: false,
            } => Node::OwnedString(raw_str(&src, *span).into()),
            Node::String {
                span,
                escaped: true,
            } => Node::OwnedString(crate::text::unescape(span.slice(src.input())).into()),
            Node::OwnedString(text) => Node::OwnedString(text.clone()),
            Node::Array(items) => {
                let imported = items
                    .iter()
                    .map(|&c| {
                        let (owner, id) = src.resolve_owner(c);
                        self.arena.push_foreign(owner, id)
                    })
                    .collect();
                Node::Array(imported)
            }
            Node::Object(entries) => {
                let imported = entries
                    .iter()
                    .map(|(key, c)| {
                        let (owner, id) = src.resolve_owner(*c);
                        let key = Key::Owned(key.unescaped(src.input()).into());
                        (key, self.arena.push_foreign(owner, id))
                    })
                    .collect();
                Node::Object(imported)
            }
        };
        self.arena.push_node(copied)
    }

    fn new_child(&mut self, value: NewValue) -> Child {
        match value {
            NewValue::Null => Child::local(self.arena.push_node(Node::Null)),
            NewValue::Bool(b) => Child::local(self.arena.push_node(Node::Bool(b))),
            NewValue::Int(i) => Child::local(
                self.arena
                    .push_node(Node::OwnedNumber(i.to_string().into())),
            ),
            NewValue::Float(f) => {
                let number = serde_json::Number::from_f64(f).expect("float values must be finite");
                Child::local(
                    self.arena
                        .push_node(Node::OwnedNumber(number.to_string().into())),
                )
            }
            NewValue::String(s) => {
                Child::local(self.arena.push_node(Node::OwnedString(s.into_boxed_str())))
            }
            NewValue::Node(handle) => self.arena.push_foreign(handle.arena, handle.node),
        }
    }

    fn find_member(&self, obj: NodeId, key: &str) -> Option<usize> {
        let Node::Object(entries) = self.arena.node(obj) else {
            return None;
        };
        let input = self.arena.input();
        entries.iter().position(|(k, _)| k.matches_str(input, key))
    }

    fn object_child(&self, obj: NodeId, index: usize) -> Child {
        let Node::Object(entries) = self.arena.node(obj) else {
            unreachable!("caller checked the node is an object");
        };
        entries[index].1
    }

    fn set_object_child(&mut self, obj: NodeId, index: usize, child: Child) {
        let Node::Object(entries) = self.arena.node_mut(obj) else {
            unreachable!("caller checked the node is an object");
        };
        entries[index].1 = child;
    }

    fn array_len(&self, arr: NodeId) -> usize {
        let Node::Array(items) = self.arena.node(arr) else {
            unreachable!("caller checked the node is an array");
        };
        items.len()
    }

    fn array_child(&self, arr: NodeId, index: usize) -> Child {
        let Node::Array(items) = self.arena.node(arr) else {
            unreachable!("caller checked the node is an array");
        };
        items[index]
    }

    fn set_array_child(&mut self, arr: NodeId, index: usize, child: Child) {
        let Node::Array(items) = self.arena.node_mut(arr) else {
            unreachable!("caller checked the node is an array");
        };
        items[index] = child;
    }

    /// The shape of a child, resolving foreign references.
    fn child_shape(&self, child: Child) -> Shape {
        let (arena, id) = crate::arena::resolve(&self.arena, child);
        shape_of(arena.node(id))
    }
}

impl Default for DocumentBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn raw_str(arena: &Arena, span: crate::node::Span) -> &str {
    std::str::from_utf8(span.slice(arena.input())).expect("validated at parse")
}
