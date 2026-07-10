//! Body read timeout layers for request and response body streams.
//!
//! [`RequestBodyReadTimeoutLayer`] wraps incoming request bodies with configurable read
//! deadlines. When a deadline fires the response future resolves with `408 Request Timeout`,
//! without requiring the inner service to observe or propagate the error.
//!
//! [`ResponseBodyReadTimeoutLayer`] wraps response bodies from an upstream. When a deadline
//! fires, `poll_frame` returns an error that propagates to the caller reading the body.
//!
//! # Layer placement
//!
//! **Request body timeout** — place after the apollo-errors [`ErrorLayer`] so the rejection
//! is rendered into a response. If you serve web browser clients, place both after the
//! [`CorsLayer`] too. Place before anything that reads the request body.
//!
//! **Response body timeout** — apply on the outbound (client) side, wrapping the service that
//! makes upstream requests.
//!
//! [`ErrorLayer`]: apollo_errors::tower_http::ErrorLayer
//! [`CorsLayer`]: apollo_cors::CorsLayer

mod service;
mod timed_body;

pub use service::ReadTimeoutConfig;
pub use service::RequestBodyReadTimeoutLayer;
pub use service::RequestBodyReadTimeoutService;
pub use service::ResponseBodyReadTimeoutLayer;
pub use service::ResponseBodyReadTimeoutService;
pub use timed_body::ReadTimeoutError;
pub use timed_body::ResponseTimedBody;
pub use timed_body::TimedBody;
pub(crate) use timed_body::TimeoutKind;
