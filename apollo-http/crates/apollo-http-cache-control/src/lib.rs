//! Reads HTTP `Cache-Control` headers following RFC 9111.
//!
//! [`CacheControl::from_headers`] reads a response's `Cache-Control` and `Age` headers into a
//! [`CacheControl`], whose readers tell a cache whether and for how long it may keep the response.
//!
//! ```
//! use std::time::{Duration, Instant};
//!
//! use apollo_http_cache_control::CacheControl;
//! use http::HeaderMap;
//! use http::header::CACHE_CONTROL;
//!
//! let mut headers = HeaderMap::new();
//! headers.insert(CACHE_CONTROL, "public, max-age=300".parse()?);
//!
//! let now = Instant::now();
//! let value = CacheControl::from_headers(&headers, now).expect("header present");
//! assert!(value.public());
//! assert_eq!(value.shared_max_age(now), Some(Duration::from_secs(300)));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod cache_control;
mod parse;

pub use cache_control::CacheControl;
