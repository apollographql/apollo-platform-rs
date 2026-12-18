//! Reads HTTP `Cache-Control` headers following RFC 9111 and combines those of several upstream
//! responses into one.
//!
//! [`CacheControl::from_headers`] reads a response's `Cache-Control` and `Age` headers into a
//! [`CacheControl`], whose readers tell a cache whether and for how long it may keep the response.
//! [`Combined`] combines the values of several responses into one that is no more permissive than
//! any of them, and [`CacheControl::write_headers`] writes a value to the response you send.
//!
//! ```
//! use std::time::{Duration, Instant};
//!
//! use apollo_http_cache_control::{CacheControl, Combined};
//! use http::HeaderMap;
//! use http::header::CACHE_CONTROL;
//!
//! let received_at = Instant::now();
//! let mut upstream = Vec::new();
//! for header in ["public, max-age=300", "Private, max-age=60"] {
//!     let mut headers = HeaderMap::new();
//!     headers.insert(CACHE_CONTROL, header.parse()?);
//!     upstream.push(CacheControl::from_headers(&headers, received_at));
//! }
//!
//! let combined: Combined = upstream.into_iter().collect();
//! let mut response = HeaderMap::new();
//! combined
//!     .finish()
//!     .write_headers(&mut response, received_at + Duration::from_secs(10));
//! assert_eq!(response[CACHE_CONTROL], "max-age=50, private");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cache_control;
mod combine;
mod parse;
mod write;

pub use cache_control::CacheControl;
pub use combine::Combined;
