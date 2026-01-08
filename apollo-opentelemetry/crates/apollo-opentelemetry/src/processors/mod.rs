//! Telemetry processors for rate limiting and batching.
//!
//! Processors sit between the telemetry SDK and exporters, providing
//! batching, rate limiting, and other processing capabilities.

pub mod logs;
mod rate_limiter;
pub mod trace;

pub use rate_limiter::{RateLimiter, RateLimiterStats};
