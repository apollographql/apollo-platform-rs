//! Fake implementations of service traits for testing
//!
//! These implementations use in-memory storage for deterministic tests.

mod file;

pub use file::FakeFileOps;
