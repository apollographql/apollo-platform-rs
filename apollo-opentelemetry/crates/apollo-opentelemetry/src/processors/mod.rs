//! Telemetry processors for rate limiting.
//!
//! This module provides rate limiting utilities that can be used with
//! OpenTelemetry processors to prevent cost overruns from runaway telemetry.

mod clock;
pub(crate) mod logs;
mod rate_limiter;
pub(crate) mod trace;

pub(crate) use rate_limiter::RateLimiter;
