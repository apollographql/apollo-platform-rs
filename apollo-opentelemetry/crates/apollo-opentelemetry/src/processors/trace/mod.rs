//! Trace processing utilities.

#[cfg(feature = "datadog")]
mod datadog_filtering;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
mod datadog_measured;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
mod datadog_naming;
mod rate_limited;
#[cfg(test)]
mod test_helpers;

#[cfg(feature = "datadog")]
pub(crate) use datadog_filtering::DatadogFilteringProcessor;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
pub(crate) use datadog_measured::DatadogMeasuredProcessor;
#[cfg(any(feature = "datadog", feature = "datadog-otlp"))]
pub(crate) use datadog_naming::DatadogSpanRenamingProcessor;
pub(crate) use rate_limited::RateLimitedSpanProcessor;
