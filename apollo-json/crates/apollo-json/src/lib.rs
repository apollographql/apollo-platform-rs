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
