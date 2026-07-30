//! Arena-backed JSON document model with structural sharing and zero-copy
//! pass-through serialization.
//!
//! A parsed [`Document`] keeps its input bytes and all nodes in one arena
//! behind a single atomic refcount. Leaf scalars are spans into the input —
//! numbers parse and strings unescape lazily on access, and serializing an
//! untouched document emits the original bytes verbatim. Subtrees can be
//! shared across documents by reference through [`NodeHandle`]s; a handle
//! keeps its arena alive and is `Send + Sync + 'static`. Mutation goes
//! through [`DocumentBuilder`]: in place for nodes the builder owns, copy-on-
//! write path copying for nodes shared with other documents.
//!
//! Parsing, serialization, conversion, and drop are all iterative with
//! explicit stacks, and parsing enforces configurable depth and arena-size
//! limits ([`ParseOptions`]).
//!
//! This crate currently parses with a portable pure-Rust scanner; it has no
//! SIMD acceleration, so raw parse throughput trails SIMD parsers.
//!
//! # Example
//! ```
//! use apollo_json::{Document, DocumentBuilder, NewValue, PathSegment};
//!
//! let a = Document::parse(br#"{"user":{"id":1,"name":"ada"}}"#.to_vec())?;
//! let b = Document::parse(br#"{"labels":["x","y"]}"#.to_vec())?;
//!
//! // Compose a response that references subtrees of both documents.
//! let mut builder = DocumentBuilder::new();
//! builder.set(
//!     &[PathSegment::Key("user")],
//!     NewValue::Node(a.root_handle().get("user").unwrap()),
//! )?;
//! builder.set(
//!     &[PathSegment::Key("labels")],
//!     NewValue::Node(b.root_handle().get("labels").unwrap()),
//! )?;
//! let composed = builder.seal();
//! drop((a, b)); // the composition keeps both arenas alive
//!
//! assert_eq!(
//!     composed.to_vec(),
//!     br#"{"user":{"id":1,"name":"ada"},"labels":["x","y"]}"#
//! );
//! # Ok::<(), apollo_json::JsonError>(())
//! ```
//!
//! Sharing pins whole arenas: retaining one handle keeps everything parsed
//! alongside it resident. The retention boundary is
//! [`Document::into_self_contained`] — free for documents that already own
//! everything they reference — which anything storing documents beyond the
//! request lifecycle (caches, subscriptions) must call or require. Use
//! [`NodeHandle::detach`] to extract a single fragment the same way.

mod arena;
mod builder;
mod convert;
mod detach;
mod document;
mod error;
mod node;
mod options;
mod parse;
mod serialize;
mod simd;
mod slab;
mod stream;
mod text;

pub use builder::{DocumentBuilder, NewValue, PathSegment};
pub use document::{Document, JsonKind, NodeHandle, ValueRef};
pub use error::JsonError;
pub use options::ParseOptions;
pub use stream::Chunks;
