//! Trace processing utilities.

#[cfg(feature = "datadog-otlp")]
mod datadog_measured;
mod rate_limited;
#[cfg(test)]
mod test_helpers;

#[cfg(feature = "datadog-otlp")]
pub(crate) use datadog_measured::DatadogMeasuredProcessor;
pub(crate) use rate_limited::RateLimitedSpanProcessor;
