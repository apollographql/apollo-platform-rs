//! Snapshot-based test providers for testing telemetry.
//!
//! These providers capture telemetry and assert against snapshots on drop.

mod meter;
mod tracer;

pub use meter::TestMeterProvider;
pub use tracer::{SnapshotSpanProcessor, TestTracerProvider};
