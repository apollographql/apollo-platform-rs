//! Deterministic model of a bump arena's allocation layout for a parsed
//! JSON document, used to measure how much memory each refcounting
//! granularity pins when a fraction of the document is retained.
//!
//! The model follows the intended apollo-json layout: the arena owns a copy
//! of the input bytes, leaf scalars are spans into that copy, and container
//! nodes are flat vectors bump-allocated when the container closes (DFS
//! completion order). Under that discipline every allocation belonging to a
//! subtree lands between entering and leaving the subtree, so a subtree
//! occupies one contiguous node-arena range plus one contiguous input range —
//! which is what makes chunk-level pinning computable without a real parser.

use serde_json::Value;

/// Bytes per node handle (tagged word + data word, the sonic-rs layout).
const NODE_BYTES: usize = 16;
/// Bytes per object entry: key span node + value node in a flat vector.
const PAIR_BYTES: usize = 2 * NODE_BYTES;

/// A subtree's extent: its allocations in the node arena and the input span
/// its leaves point into, both contiguous, plus its serialized size.
#[derive(Clone, Copy, Debug)]
pub struct Subtree {
    pub node_range: (usize, usize),
    pub input_range: (usize, usize),
    pub serialized_bytes: usize,
}

/// The simulated arena for one document.
pub struct Layout {
    /// Total node-arena bytes.
    pub node_bytes: usize,
    /// Total input bytes (owned by the arena).
    pub input_bytes: usize,
    /// Every object/array subtree in the document, DFS order.
    pub subtrees: Vec<Subtree>,
}

impl Layout {
    /// Total resident bytes for the document (nodes + input copy).
    pub fn total_bytes(&self) -> usize {
        self.node_bytes + self.input_bytes
    }
}

/// Simulates parsing `json` into a bump arena and records every subtree's
/// extent.
pub fn simulate(json: &str) -> Layout {
    let value: Value = serde_json::from_str(json).expect("fixture parses");
    let mut sim = Sim {
        node_cursor: 0,
        input_cursor: 0,
        subtrees: Vec::new(),
    };
    sim.walk(&value);
    Layout {
        node_bytes: sim.node_cursor,
        input_bytes: json.len(),
        subtrees: sim.subtrees,
    }
}

struct Sim {
    node_cursor: usize,
    input_cursor: usize,
    subtrees: Vec<Subtree>,
}

impl Sim {
    /// Walks a value, advancing the bump cursors. The input cursor advances
    /// only by each token's own bytes, so nested spans nest rather than
    /// double-count.
    fn walk(&mut self, value: &Value) {
        let node_start = self.node_cursor;
        let input_start = self.input_cursor;
        match value {
            Value::Null => self.input_cursor += 4,
            Value::Bool(b) => self.input_cursor += if *b { 4 } else { 5 },
            Value::Number(n) => self.input_cursor += n.to_string().len(),
            Value::String(s) => self.input_cursor += s.len() + 2,
            Value::Array(items) => {
                self.input_cursor += 2 + items.len().saturating_sub(1);
                for item in items {
                    self.walk(item);
                }
                // The element vector is allocated when the array closes.
                self.node_cursor += items.len() * NODE_BYTES;
            }
            Value::Object(entries) => {
                self.input_cursor += 2 + entries.len().saturating_sub(1);
                for (key, item) in entries {
                    self.input_cursor += key.len() + 3; // "key":
                    self.walk(item);
                }
                self.node_cursor += entries.len() * PAIR_BYTES;
            }
        }
        if matches!(value, Value::Array(_) | Value::Object(_)) {
            self.subtrees.push(Subtree {
                node_range: (node_start, self.node_cursor),
                input_range: (input_start, self.input_cursor),
                serialized_bytes: self.input_cursor - input_start,
            });
        }
    }
}

/// Result of pinning a retained set under one refcounting granularity.
#[derive(Debug)]
pub struct Pinning {
    pub retained_bytes: usize,
    pub pinned_bytes: usize,
    /// Total refcount targets touched when sharing the retained set once
    /// (1 per subtree for whole-arena; chunks spanned for chunk-level).
    pub refcount_targets: usize,
}

impl Pinning {
    pub fn amplification(&self) -> f64 {
        self.pinned_bytes as f64 / self.retained_bytes as f64
    }
}

/// Selects entity-sized subtrees (seeded, spread across the document) until
/// `fraction` of the document's serialized size is retained.
pub fn select_retained(layout: &Layout, fraction: f64) -> Vec<Subtree> {
    let target = (layout.input_bytes as f64 * fraction) as usize;
    let candidates: Vec<&Subtree> = layout
        .subtrees
        .iter()
        .filter(|s| s.serialized_bytes >= 64 && s.serialized_bytes <= 8192)
        .collect();
    if candidates.is_empty() {
        return Vec::new();
    }
    // Deterministic spread: take every k-th candidate until the target is
    // hit, with the stride sized so the picks span the whole document.
    let avg = candidates.iter().map(|s| s.serialized_bytes).sum::<usize>() / candidates.len();
    let picks_needed = (target / avg.max(1)).max(1);
    let step = (candidates.len() / picks_needed).max(1);
    let mut retained = Vec::new();
    let mut total = 0;
    let mut i = 0;
    while i < candidates.len() && total < target {
        let s = candidates[i];
        retained.push(*s);
        total += s.serialized_bytes;
        i += step;
    }
    retained
}

/// Pinned residency under whole-arena refcounting: any retained subtree pins
/// the entire arena (nodes + input).
pub fn pin_whole_arena(layout: &Layout, retained: &[Subtree]) -> Pinning {
    Pinning {
        retained_bytes: retained.iter().map(|s| s.serialized_bytes).sum(),
        pinned_bytes: if retained.is_empty() {
            0
        } else {
            layout.total_bytes()
        },
        refcount_targets: retained.len(),
    }
}

/// Pinned residency under chunk-level refcounting with `chunk_size` chunks:
/// a retained subtree pins the node-arena chunks and input chunks its ranges
/// overlap.
pub fn pin_chunked(retained: &[Subtree], chunk_size: usize) -> Pinning {
    let mut node_chunks = std::collections::BTreeSet::new();
    let mut input_chunks = std::collections::BTreeSet::new();
    let mut refcount_targets = 0;
    for s in retained {
        let (ns, ne) = s.node_range;
        let (is_, ie) = s.input_range;
        let node_span = ns / chunk_size..=ne.saturating_sub(1).max(ns) / chunk_size;
        let input_span = is_ / chunk_size..=ie.saturating_sub(1).max(is_) / chunk_size;
        refcount_targets += node_span.clone().count() + input_span.clone().count();
        node_chunks.extend(node_span);
        input_chunks.extend(input_span);
    }
    Pinning {
        retained_bytes: retained.iter().map(|s| s.serialized_bytes).sum(),
        pinned_bytes: (node_chunks.len() + input_chunks.len()) * chunk_size,
        refcount_targets,
    }
}
