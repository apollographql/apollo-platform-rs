//! Trace processing utilities.

#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
mod datadog_filtering;
#[cfg(feature = "datadog-otlp")]
mod datadog_full_stream;
#[cfg(feature = "datadog-otlp")]
mod datadog_measured;
mod rate_limited;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
mod span_edit;
#[cfg(test)]
mod test_helpers;

#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
pub(crate) use datadog_filtering::DatadogFilteringProcessor;
#[cfg(feature = "datadog-otlp")]
pub(crate) use datadog_full_stream::DatadogFullStreamProcessor;
#[cfg(feature = "datadog-otlp")]
pub(crate) use datadog_measured::DatadogMeasuredProcessor;
pub(crate) use rate_limited::RateLimitedSpanProcessor;
