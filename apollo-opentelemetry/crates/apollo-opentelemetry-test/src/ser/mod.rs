//! Serializable telemetry types for snapshot testing.
//!
//! These types are internal and used by macros for YAML serialization.

mod logs;
pub mod metrics;
mod traces;
mod value_match;

pub use logs::Log;
pub use metrics::ResourceMetrics;
pub use traces::{Event, Link, Span};
pub use value_match::{AttributeMatcher, describe_any_value, describe_value, expect_string_body};
