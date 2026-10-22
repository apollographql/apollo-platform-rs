//! Type support for configuration values.
//!
//! This module provides wrappers for common external types that can be used in
//! configuration.

mod arc;
mod array;
mod boxed;
#[cfg(feature = "bytesize")]
mod bytesize;
mod collections;
mod option;
mod slice;

#[cfg(feature = "duration")]
mod duration;
#[cfg(feature = "grpc")]
mod grpc;
#[cfg(feature = "http")]
mod http;
#[cfg(feature = "indexmap")]
mod indexmap;
mod ip;
#[cfg(feature = "regex")]
mod regex;
mod socket;
#[cfg(feature = "url")]
mod url;

#[cfg(feature = "bytesize")]
pub use bytesize::ByteSize;
#[cfg(feature = "duration")]
pub use duration::Duration;
#[cfg(feature = "grpc")]
pub use grpc::{MetadataKey, MetadataValue};
#[cfg(feature = "http")]
pub use http::{HeaderMap, HeaderName, HeaderValue, Method, Uri};
pub use ip::{IpAddr, Ipv4Addr, Ipv6Addr};
#[cfg(feature = "regex")]
pub use regex::Regex;
pub use socket::{SocketAddr, SocketAddrV4, SocketAddrV6};
#[cfg(feature = "url")]
pub use url::Url;
