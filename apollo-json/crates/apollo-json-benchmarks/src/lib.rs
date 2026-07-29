//! Benchmark harness and shared corpus for the apollo-json benchmark gate.
//!
//! This crate is internal tooling: it generates the size × shape fixture
//! matrix consumed by the Criterion benches under `benches/`. See the crate
//! README for how to run the harness and record results.

pub mod fixtures;
