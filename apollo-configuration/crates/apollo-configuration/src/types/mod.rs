//! Type support for configuration values.
//!
//! This module provides wrappers for common external types that can be used in
//! configuration.

mod arc;
mod boxed;
mod hashmap;
mod option;
mod path_buf;
mod vec;

#[cfg(feature = "duration")]
mod duration;
#[cfg(feature = "grpc")]
mod grpc;
#[cfg(feature = "http")]
mod http;
mod ip;
#[cfg(feature = "regex")]
mod regex;
mod socket;
#[cfg(feature = "url")]
mod url;

#[cfg(feature = "duration")]
pub use duration::Duration;
#[cfg(feature = "grpc")]
pub use grpc::{MetadataKey, MetadataValue};
#[cfg(feature = "http")]
pub use http::{HeaderName, HeaderValue, Method, Uri};
pub use ip::{IpAddr, Ipv4Addr, Ipv6Addr};
pub use path_buf::{has_extension, is_dir, is_file, non_empty};
#[cfg(feature = "regex")]
pub use regex::Regex;
pub use socket::{SocketAddr, SocketAddrV4, SocketAddrV6};
#[cfg(feature = "url")]
pub use url::Url;
