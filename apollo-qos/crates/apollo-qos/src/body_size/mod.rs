//! Body size limiting for incoming HTTP requests.
//!
//! [`LimitedBody`] wraps any [`http_body::Body`] and counts bytes as they are polled. When the
//! cumulative byte count exceeds a configured threshold it fires a [`BodyLimitObserver`] so an
//! enclosing service can short-circuit the request immediately, without requiring the inner
//! reader to observe and propagate any error.

mod limited_body;

pub use limited_body::BodyLimitObserver;
pub use limited_body::LimitedBody;
pub use limited_body::ObserverOutcome;
