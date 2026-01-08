//! Trace processing utilities.

#[cfg(feature = "datadog")]
pub mod datadog;
mod rate_limited;

#[cfg(feature = "datadog")]
pub use datadog::{DatadogNativeSpanProcessor, DatadogOtlpSpanProcessor};
pub use rate_limited::{
    RateLimitedSpanProcessor, build_batch_span_processor, build_rate_limited_span_processor,
};
