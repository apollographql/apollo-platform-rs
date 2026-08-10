//! Arena-backed JSON document model with structural sharing and zero-copy
//! pass-through serialization.
//!
//! A parsed [`Document`] keeps its input bytes and all nodes in one arena
//! behind a single atomic refcount. Leaf scalars are spans into the input —
//! numbers parse and strings unescape lazily on access, and serializing an
//! untouched document emits the original bytes verbatim. Subtrees can be
//! shared across documents by reference through [`Value`] handles; a
//! [`Value`] keeps its arena alive and is `Send + Sync + 'static`. Mutation goes
//! through [`DocumentBuilder`]: in place for nodes the builder owns, copy-on-
//! write path copying for nodes shared with other documents.
//!
//! Parsing, serialization, conversion, and drop are all iterative with
//! explicit stacks, and parsing enforces configurable depth and arena-size
//! limits ([`ParseOptions`]).
//!
//! Typed access goes through serde in both directions: [`from_document`]
//! and [`from_value`] deserialize any `T: serde::Deserialize` straight off
//! the parsed nodes, borrowing escape-free strings zero-copy;
//! [`from_slice`] and [`from_str`] deserialize in a single streaming pass
//! without building a document; and [`to_document`] builds a document from
//! any `T: serde::Serialize`. Fields typed [`Value`] or [`Document`] cross
//! serde without a rebuild — captured on deserialize, adopted on serialize —
//! and reserialize byte-identically.
//!
//! # Example
//! ```
//! use apollo_json::{Document, DocumentBuilder};
//!
//! let a = Document::parse(br#"{"user":{"id":1,"name":"ada"}}"#.to_vec())?;
//! let b = Document::parse(br#"{"labels":["x","y"]}"#.to_vec())?;
//!
//! // Compose a response that references subtrees of both documents.
//! let mut builder = DocumentBuilder::new();
//! builder.set("user", a.root_handle().get("user").unwrap())?;
//! builder.set("labels", b.root_handle().get("labels").unwrap())?;
//! let composed = builder.seal();
//! drop((a, b)); // the composition keeps both arenas alive
//!
//! // Edit through cursors, then seal back into an immutable document.
//! let mut builder = composed.edit();
//! builder.get_mut("user")?.set("id", 2)?;
//! assert_eq!(
//!     builder.seal().to_vec(),
//!     br#"{"user":{"id":2,"name":"ada"},"labels":["x","y"]}"#
//! );
//! # Ok::<(), apollo_json::JsonError>(())
//! ```
//!
//! Typed access is plain serde, and a field typed [`Value`] captures its
//! subtree by reference — raw literals survive untouched:
//! ```
//! use apollo_json::Value;
//! use serde::Deserialize;
//!
//! #[derive(Deserialize)]
//! struct Event {
//!     id: u64,
//!     payload: Value,
//! }
//!
//! let event: Event = apollo_json::from_str(r#"{"id":7,"payload":{"price":1.50}}"#)?;
//! assert_eq!(event.id, 7);
//! assert_eq!(event.payload.to_vec(), br#"{"price":1.50}"#);
//! # Ok::<(), apollo_json::JsonError>(())
//! ```
//!
//! Sharing pins whole arenas: retaining one handle keeps everything parsed
//! alongside it resident. The retention boundary is
//! [`Document::into_self_contained`] — free for documents that already own
//! everything they reference — which anything storing documents beyond the
//! request lifecycle (caches, subscriptions) must call or require. Use
//! [`Value::detach`] to extract a single fragment the same way.
//!
//! # Limitations
//!
//! Each of these is a consequence of the arena representation, not an
//! implementation gap. A [`Value`] is a reference — an arena plus a node
//! index — rather than a self-contained tree; that is what makes parsing
//! one allocation, sharing one refcount bump, and pass-through serialization
//! byte-identical. Anything that requires a value to exist apart from its
//! arena runs into one of the points below.
//!
//! ## Capture cannot cross serde's buffering — and panics
//!
//! Serde's data model carries data (strings, numbers, maps), never
//! references, so a [`Value`] field crosses serde through a side channel
//! that only this crate's deserializers answer. Two situations make that
//! side channel unreachable, and both panic:
//!
//! - **A foreign deserializer** (`serde_json`, a web framework's `.json()`,
//!   `serde_yaml`, ...) has no arena to hand over. No input makes such a
//!   call succeed.
//! - **Serde's internal buffering** — `#[serde(flatten)]`, untagged enums,
//!   and internally tagged enums — copies the input into serde's own owned
//!   tree and replays it, because for those shapes serde cannot know the
//!   target types until it has read past the data. The replay happens inside
//!   the code `serde::Deserialize` derives generate, so no deserializer
//!   implementation can prevent it, and by replay time the arena is gone.
//!   This holds even when this crate's own deserializer drives from the
//!   outside. Adjacently tagged enums buffer only when the content member
//!   precedes the tag in the input, which makes them fail by JSON key
//!   order — treat them as unsupported.
//!
//! The panic is deliberate. The compiled code can never work, so this is a
//! defect in the calling code rather than a runtime condition — and an
//! error is worse than useless here, because deserialization errors get
//! consumed as control flow: a fallback arm silently changes behavior and a
//! cache treats a failed read as a miss, turning the defect into invisible
//! degradation.
//!
//! To parse an envelope whose *shape* needs those serde features — a tagged
//! protocol message carrying a JSON payload — parse the whole body with
//! this crate and read the envelope by key instead. A parsed document is
//! randomly addressable, so the tag's position never matters (the property
//! serde buys with buffering), and the payload subtree is captured from the
//! same arena by reference:
//! ```
//! use apollo_json::Document;
//!
//! let bytes = br#"{"payload":{"n":1.50},"type":"next"}"#.to_vec();
//! let message = Document::parse(bytes)?;
//! let root = message.root_handle();
//! assert_eq!(root.get("type").unwrap().as_string().as_deref(), Some("next"));
//! let payload = root.get("payload").unwrap(); // shares the arena — no copy
//! assert_eq!(payload.to_vec(), br#"{"n":1.50}"#);
//! # Ok::<(), apollo_json::JsonError>(())
//! ```
//!
//! Serialization is unaffected: serde serializes by streaming, never by
//! buffering, so a [`Value`] field serializes through any serializer — as an
//! arena reference under this crate's serializer, structurally under a
//! foreign one (where number spelling may normalize, e.g. `1.50` to `1.5`).
//!
//! ## Retention pins the whole arena
//!
//! A handle keeps its entire source arena resident, however small the
//! subtree it names — the same failure mode as slicing a large buffer with
//! `bytes::Bytes`. Request-scoped values are fine; anything stored past the
//! request (caches, subscriptions, deduplication state) must sever the pin
//! with [`Value::detach`] or [`Document::into_self_contained`], which
//! deep-copy into a minimal arena. Per-node refcounts would remove the
//! pinning and are rejected on purpose: they would reintroduce scattered
//! atomics and per-node drop traversal, the costs this crate exists to
//! avoid.
//!
//! ## Reading a document under construction requires [`BuilderRef`]
//!
//! A container that grows inside a [`DocumentBuilder`] lives in an overlay
//! owned by the builder until [`DocumentBuilder::seal`] packs it. A sealed
//! reader ([`ValueRef`]) cannot see overlays, so reads during assembly go
//! through [`BuilderRef`] (from [`DocumentBuilder::value`] or
//! [`ValueMut::value`]), which resolves them.
//!
//! ## Serialized output can exceed in-memory size
//!
//! Documents are DAGs: adopting a subtree stores a reference, and
//! serialization expands every reference. Size accounting for limits or
//! cost analysis must measure serialized expansion, not arena bytes.

mod arena;
mod builder;
mod construct;
mod convert;
mod cursor;
mod de;
mod detach;
mod document;
mod error;
mod handoff;
mod lex;
mod node;
mod options;
mod parse;
mod peek;
mod ser;
mod serialize;
mod simd;
mod slab;
mod stream;
mod text;
mod utf8;

pub use builder::{DocumentBuilder, NewValue, PathSegment};
pub use cursor::ValueMut;
pub use de::{from_document, from_slice, from_slice_with_buffers, from_str, from_value};
pub use document::{Document, JsonKind, Value, ValueRef};
pub use error::JsonError;
pub use options::ParseOptions;
pub use parse::ParseBuffers;
pub use peek::BuilderRef;
pub use ser::to_document;
pub use stream::Chunks;
