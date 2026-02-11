//! Trace processing utilities.

mod rate_limited;

#[cfg(any(
    feature = "otlp",
    feature = "honeycomb",
    feature = "new-relic",
    feature = "grafana-cloud",
    feature = "datadog-otlp"
))]
pub(crate) use rate_limited::RateLimitedSpanProcessor;
