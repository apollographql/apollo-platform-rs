//! Benchmark harness and shared corpus for the apollo-json benchmark gate.
//!
//! This crate is internal tooling: it generates the size × shape fixture
//! matrix, exposes the vendored JSONTestSuite differential corpus, and adapts
//! the measured JSON stacks (the `serde_json_bytes`, `sonic-rs`, and
//! `simd-json` baselines, plus `apollo-json` itself) to a common interface
//! consumed by the Criterion benches under `benches/`. See the crate README
//! for how to run the harness and record results.

pub mod baselines;
pub mod compose;
pub mod corpus;
pub mod fixtures;
