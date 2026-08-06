//! Shared Criterion tuning for the bench targets.

use std::time::Duration;

use apollo_json_benchmarks::fixtures::Size;
use criterion::BenchmarkGroup;
use criterion::measurement::WallTime;

/// Applies per-size sampling settings to the benches registered next in the
/// group. Larger fixtures get fewer samples and a longer measurement window
/// so the full matrix completes in a practical time (~20 minutes).
pub fn tune(group: &mut BenchmarkGroup<'_, WallTime>, size: Size) {
    let (samples, measurement) = match size {
        Size::Kb1 | Size::Kb10 | Size::Kb100 => (50, Duration::from_millis(1500)),
        Size::Mb1 => (20, Duration::from_millis(2000)),
        Size::Mb10 => (10, Duration::from_millis(3000)),
    };
    group.sample_size(samples);
    group.measurement_time(measurement);
    group.warm_up_time(Duration::from_millis(500));
}
