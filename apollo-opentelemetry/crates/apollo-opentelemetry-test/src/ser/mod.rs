//! Serializable telemetry types for snapshot testing.
//!
//! These types are internal and used by macros for YAML serialization.

mod logs;
pub mod metrics;
mod traces;

pub use logs::Log;
pub use metrics::ResourceMetrics;
pub use traces::Span;
