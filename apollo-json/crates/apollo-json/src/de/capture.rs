//! Capture of shared subtrees into [`Value`] and [`Document`] fields.
//!
//! Serde's data model cannot carry an `Arc` in band, so capture uses the
//! same in-band signalling trick as `serde_json`'s `RawValue`: the
//! `Deserialize` impls below request `deserialize_newtype_struct` with a
//! private marker name, the crate's deserializer recognizes it and stashes
//! the `(Arc<Arena>, NodeId)` pair in a thread-local slot, and the visitor
//! takes it back out. The subtree is shared, never rebuilt: one refcount
//! bump, and reserialization stays byte-identical.
//!
//! On any other `Deserializer` the marker goes unrecognized, the slot stays
//! empty, and deserialization fails — including serde's internal buffering
//! for `flatten` and untagged enums, which replays values through a generic
//! content deserializer (the same limitation `RawValue` has).

use std::cell::Cell;
use std::sync::Arc;

use serde::de::{self, Visitor};

use crate::arena::Arena;
use crate::document::{Document, Value};
use crate::error::JsonError;
use crate::node::NodeId;

/// Marker name signalling a capture request through
/// `deserialize_newtype_struct`.
pub(super) const TOKEN: &str = "$apollo_json::private::Capture";

thread_local! {
    /// Hand-off slot between [`stash`] (the deserializer side) and the
    /// visitor in the `Deserialize` impls (the receiving side).
    static CAPTURED: Cell<Option<(Arc<Arena>, NodeId)>> = const { Cell::new(None) };
}

/// Places the subtree in the hand-off slot for the visitor to take.
fn stash(arena: Arc<Arena>, node: NodeId) {
    CAPTURED.with(|slot| slot.set(Some((arena, node))));
}

/// Empties the hand-off slot so a request that never took its capture cannot
/// leak it into a later deserialization.
fn clear() {
    CAPTURED.with(Cell::take);
}

/// Error text for a capture request served by anything other than this
/// crate's deserializers.
const CANNOT_CAPTURE: &str = "apollo_json::Value and apollo_json::Document can only be \
     deserialized from apollo-json deserializers (and not through serde's internal \
     buffering, e.g. flatten or untagged enums)";

struct CaptureVisitor;

impl<'de> Visitor<'de> for CaptureVisitor {
    type Value = (Arc<Arena>, NodeId);

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a subtree captured from an apollo-json document")
    }

    fn visit_unit<E>(self) -> Result<Self::Value, E>
    where
        E: de::Error,
    {
        CAPTURED
            .with(Cell::take)
            .ok_or_else(|| E::custom(CANNOT_CAPTURE))
    }

    fn visit_newtype_struct<D>(self, _deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        // A deserializer that does not recognize the marker falls through to
        // here (serde_json, serde's flatten/untagged content buffering, ...).
        Err(de::Error::custom(CANNOT_CAPTURE))
    }
}

impl<'de> de::Deserialize<'de> for Value {
    /// Captures the value's subtree by reference when driven by this crate's
    /// deserializers ([`from_document`](crate::from_document) and friends):
    /// the handle shares the source arena — one refcount bump, no copy — and
    /// reserializes byte-identically. Fails on any other deserializer.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        let (arena, node) = deserializer.deserialize_newtype_struct(TOKEN, CaptureVisitor)?;
        Ok(Value { arena, node })
    }
}

impl<'de> de::Deserialize<'de> for Document {
    /// Captures the value's subtree as a document sharing the source arena;
    /// see [`Value`]'s `Deserialize` impl.
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: de::Deserializer<'de>,
    {
        let (arena, node) = deserializer.deserialize_newtype_struct(TOKEN, CaptureVisitor)?;
        Ok(Document { arena, root: node })
    }
}

/// Fulfils a capture request: stashes the deserializer's subtree and signals
/// the visitor to take it.
pub(super) fn capture<'de, V>(
    deserializer: &super::ValueDeserializer<'de>,
    visitor: V,
) -> Result<V::Value, JsonError>
where
    V: Visitor<'de>,
{
    stash(Arc::clone(deserializer.arena()), deserializer.node_id());
    let result = visitor.visit_unit();
    // The visitor takes the stash; if a foreign impl requested our marker
    // name but never collected, drop the capture rather than leak it into a
    // later deserialization.
    clear();
    result
}
