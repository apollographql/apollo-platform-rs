//! Type support for configuration values.
//!
//! This module provides newtypes that wrap common external types with appropriate
//! serde and validation support.

mod arc;
mod boxed;
mod hashmap;
mod option;
mod vec;

#[cfg(feature = "duration")]
mod duration;
#[cfg(feature = "http")]
mod http;
mod ip;
#[cfg(feature = "regex")]
mod regex;
mod socket;
#[cfg(feature = "url")]
mod url;

// Re-export newtypes for ergonomic access
#[cfg(feature = "duration")]
pub use duration::Duration;
#[cfg(feature = "http")]
pub use http::{HeaderName, HeaderValue, Method, Uri};
pub use ip::{IpAddr, Ipv4Addr, Ipv6Addr};
#[cfg(feature = "regex")]
pub use regex::Regex;
pub use socket::{SocketAddr, SocketAddrV4, SocketAddrV6};
#[cfg(feature = "url")]
pub use url::Url;
