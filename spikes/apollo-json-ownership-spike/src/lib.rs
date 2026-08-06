//! Spike prototypes for the apollo-json ownership and mutation model.
//!
//! - [`arena_model`]: deterministic simulation of a bump arena's allocation
//!   layout for real fixture documents, used to compare whole-arena vs
//!   chunk-level refcounting under the retain-1% pinning scenario.
//! - [`cow`]: a minimal copy-on-write document model exposing the two
//!   candidate mutation APIs — `make_mut`-style mutate-through-handle and a
//!   builder that is sealed into an immutable document — driven by the
//!   execution-merge workload.

pub mod arena_model;
pub mod cow;

/// Runs `f` `iters` times and returns the median wall-clock duration.
pub fn median_time(iters: usize, mut f: impl FnMut()) -> std::time::Duration {
    let mut samples = Vec::with_capacity(iters);
    for _ in 0..iters {
        let start = std::time::Instant::now();
        f();
        samples.push(start.elapsed());
    }
    samples.sort();
    samples[samples.len() / 2]
}
