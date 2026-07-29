//! The arena backing a document: the input bytes, the node store, and the
//! foreign-reference table.
//!
//! Nodes are appended to fixed-size chunks; when a chunk fills, a new chunk of
//! the same size is allocated (linear growth — no geometric doubling and no
//! worst-case pre-allocation). The whole arena carries a single atomic
//! refcount via `Arc<Arena>`; sharing a subtree bumps that one counter and
//! dropping the last reference frees whole chunks without any per-node
//! destructor traversal.

use std::mem;
use std::sync::Arc;

use crate::node::{Child, Node, NodeId};

/// Index into an arena's foreign-reference table.
pub(crate) type ForeignId = u32;

/// Nodes per full chunk: 2048 × 32-byte nodes = 64 KiB.
const CHUNK_NODES: usize = 2048;

/// A reference to a node owned by another arena. Holding the `Arc` keeps the
/// foreign arena (and everything it pins) alive.
pub(crate) struct ForeignRef {
    pub(crate) arena: Arc<Arena>,
    pub(crate) node: NodeId,
}

pub(crate) struct Arena {
    input: Box<[u8]>,
    chunks: Vec<Vec<Node>>,
    foreign: Vec<ForeignRef>,
    /// Approximate bytes retained by this arena (input, chunk capacity,
    /// container storage, owned strings). Maintained incrementally so the
    /// parser can enforce its size cap with a comparison.
    bytes: usize,
}

impl Arena {
    /// Creates an arena that owns `input`. `estimated_nodes` sizes the first
    /// chunk (clamped to one full chunk) so small documents do not pay for a
    /// full 64 KiB chunk.
    pub(crate) fn new(input: Box<[u8]>, estimated_nodes: usize) -> Self {
        let first = estimated_nodes.clamp(8, CHUNK_NODES);
        let chunk: Vec<Node> = Vec::with_capacity(first);
        let bytes = input.len() + chunk.capacity() * mem::size_of::<Node>();
        Arena {
            input,
            chunks: vec![chunk],
            foreign: Vec::new(),
            bytes,
        }
    }

    pub(crate) fn input(&self) -> &[u8] {
        &self.input
    }

    /// Attaches the input bytes after parsing (the parser reads the buffer
    /// while the arena is being built).
    pub(crate) fn set_input(&mut self, input: Box<[u8]>) {
        debug_assert!(self.input.is_empty(), "input attached twice");
        self.bytes += input.len();
        self.input = input;
    }

    /// Approximate bytes retained by this arena.
    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    pub(crate) fn node_count(&self) -> usize {
        (self.chunks.len() - 1) * CHUNK_NODES + self.chunks.last().map_or(0, Vec::len)
    }

    pub(crate) fn node(&self, id: NodeId) -> &Node {
        let id = id as usize;
        &self.chunks[id / CHUNK_NODES][id % CHUNK_NODES]
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> &mut Node {
        let id = id as usize;
        &mut self.chunks[id / CHUNK_NODES][id % CHUNK_NODES]
    }

    /// Appends a node, spilling into a new fixed-size chunk when the current
    /// one is full.
    pub(crate) fn push_node(&mut self, node: Node) -> NodeId {
        self.bytes += node_payload_bytes(&node);
        let count = self.node_count();
        let chunk = self.chunks.last_mut().expect("arena always has a chunk");
        if chunk.len() == CHUNK_NODES {
            let fresh: Vec<Node> = Vec::with_capacity(CHUNK_NODES);
            self.bytes += fresh.capacity() * mem::size_of::<Node>();
            self.chunks.push(fresh);
        } else if chunk.len() == chunk.capacity() {
            // Ramp the first (estimate-sized) chunk up to the fixed chunk
            // size; the transient waste is bounded by one chunk.
            let grow = chunk.capacity().min(CHUNK_NODES - chunk.capacity());
            chunk.reserve_exact(grow);
            self.bytes += grow * mem::size_of::<Node>();
        }
        self.chunks
            .last_mut()
            .expect("arena always has a chunk")
            .push(node);
        NodeId::try_from(count).expect("node count within arena cap")
    }

    /// Records a reference to a node owned by `arena`, keeping that arena
    /// alive for as long as this one exists.
    pub(crate) fn push_foreign(&mut self, arena: Arc<Arena>, node: NodeId) -> Child {
        let id = ForeignId::try_from(self.foreign.len()).expect("foreign count within arena cap");
        self.bytes += mem::size_of::<ForeignRef>();
        self.foreign.push(ForeignRef { arena, node });
        Child::foreign(id)
    }

    pub(crate) fn foreign_ref(&self, id: ForeignId) -> &ForeignRef {
        &self.foreign[id as usize]
    }

    /// Resolves a child slot to the arena that owns the node, cloning the
    /// owner's `Arc` for foreign children.
    pub(crate) fn resolve_owner(self: &Arc<Self>, child: Child) -> (Arc<Arena>, NodeId) {
        match child.as_local() {
            Some(id) => (Arc::clone(self), id),
            None => {
                let fref = self.foreign_ref(child.as_foreign().expect("child is foreign"));
                (Arc::clone(&fref.arena), fref.node)
            }
        }
    }
}

/// Heap bytes owned by a node beyond its 32-byte slot.
fn node_payload_bytes(node: &Node) -> usize {
    match node {
        Node::Array(children) => children.capacity() * mem::size_of::<Child>(),
        Node::Object(entries) => entries.capacity() * mem::size_of::<crate::node::Entry>(),
        Node::OwnedString(s) | Node::OwnedNumber(s) => s.len(),
        _ => 0,
    }
}

impl Drop for Arena {
    /// Releases foreign references iteratively so chains of cross-document
    /// references cannot recurse through nested arena drops.
    fn drop(&mut self) {
        let mut pending = mem::take(&mut self.foreign);
        while let Some(ForeignRef { arena, .. }) = pending.pop() {
            if let Ok(mut inner) = Arc::try_unwrap(arena) {
                // Strip the doomed arena's own references before it drops so
                // its `Drop` sees an empty table and does not recurse.
                pending.append(&mut inner.foreign);
            }
        }
    }
}

/// Resolves a child slot to a borrowed view of the owning arena and node.
/// Foreign children borrow through the arena's reference table, so the result
/// lives as long as the starting arena borrow.
pub(crate) fn resolve(arena: &Arena, child: Child) -> (&Arena, NodeId) {
    match child.as_local() {
        Some(id) => (arena, id),
        None => {
            let fref = arena.foreign_ref(child.as_foreign().expect("child is foreign"));
            (&fref.arena, fref.node)
        }
    }
}

/// Estimates the node count of a document from its input length, used to size
/// an arena's first chunk.
pub(crate) fn estimate_nodes(input_len: usize) -> usize {
    input_len / 16
}
