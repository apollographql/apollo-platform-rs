//! Body size limiting for incoming HTTP requests.
//!
//! [`BodySizeLimitLayer`] wraps incoming request bodies in a [`LimitedBody`] and
//! short-circuits with `413 Payload Too Large` the moment the configured byte 
//! threshold is crossed, without requiring downstream readers to observe and
//! propagate any error.

mod limited_body;
mod service;

pub use limited_body::LimitedBody;
pub use service::BodySizeLimitLayer;
pub use service::BodySizeLimitService;
