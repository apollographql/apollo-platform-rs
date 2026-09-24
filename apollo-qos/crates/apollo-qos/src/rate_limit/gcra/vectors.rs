//! GCRA test vectors shared by the Rust implementation and the Lua script.
//!
//! Expected values come from an independent reference implementation of the same exact
//! arithmetic. Each vector starts from an empty budget and applies its steps in order, keeping
//! the state each step returns.

use crate::rate_limit::config::RateConfig;
use crate::rate_limit::gcra::Decision;
use crate::rate_limit::gcra::QuotaSnapshot;
use std::time::Duration;

pub(crate) struct GcraVector {
    pub(crate) name: &'static str,
    pub(crate) max: u32,
    pub(crate) per_us: u64,
    pub(crate) steps: &'static [Step],
}

pub(crate) struct Step {
    pub(crate) now_us: u64,
    admitted: bool,
    remaining: u64,
    reset_after_us: u64,
    retry_after_us: Option<u64>,
}

const fn step(
    now_us: u64,
    admitted: bool,
    remaining: u64,
    reset_after_us: u64,
    retry_after_us: Option<u64>,
) -> Step {
    Step {
        now_us,
        admitted,
        remaining,
        reset_after_us,
        retry_after_us,
    }
}

impl GcraVector {
    pub(crate) fn rate(&self) -> RateConfig {
        RateConfig::new(self.max, Duration::from_micros(self.per_us)).expect("vector rate is valid")
    }
}

impl Step {
    pub(crate) fn expected(&self) -> Decision {
        let quota = QuotaSnapshot {
            remaining: self.remaining,
            reset_after: Duration::from_micros(self.reset_after_us),
        };
        match (self.admitted, self.retry_after_us) {
            (true, None) => Decision::Admitted { quota },
            (false, Some(retry)) => Decision::Rejected {
                quota,
                retry_after: Duration::from_micros(retry),
            },
            _ => unreachable!("rejections and only rejections have a retry delay"),
        }
    }
}

pub(crate) const VECTORS: &[GcraVector] = &[
    GcraVector {
        name: "burst of 3 per second, then continuous refill",
        max: 3,
        per_us: 1000000,
        steps: &[
            step(0, true, 2, 333334, None),
            step(0, true, 1, 666667, None),
            step(0, true, 0, 1000000, None),
            step(0, false, 0, 1000000, Some(333334)),
            step(333333, false, 0, 666667, Some(1)),
            step(333334, true, 0, 1000000, None),
            step(333334, false, 0, 1000000, Some(333333)),
        ],
    },
    GcraVector {
        name: "sub-millisecond refill",
        max: 3,
        per_us: 1,
        steps: &[
            step(0, true, 2, 1, None),
            step(0, true, 1, 1, None),
            step(0, true, 0, 1, None),
            step(0, false, 0, 1, Some(1)),
            step(1, true, 2, 1, None),
            step(1, true, 1, 1, None),
        ],
    },
    GcraVector {
        name: "expiry at the theoretical arrival time",
        max: 1,
        per_us: 1000,
        steps: &[
            step(0, true, 0, 1000, None),
            step(999, false, 0, 1, Some(1)),
            step(1000, true, 0, 1000, None),
            step(5000, true, 0, 1000, None),
        ],
    },
    GcraVector {
        name: "largest burst at the allowance bound",
        max: 1000000,
        per_us: 4503599627,
        steps: &[
            step(0, true, 999999, 4504, None),
            step(0, true, 999998, 9008, None),
            step(4503, true, 999997, 9008, None),
            step(4504, true, 999997, 13511, None),
        ],
    },
    GcraVector {
        name: "epoch-scale clock with a 24h refill",
        max: 7,
        per_us: 86400000000,
        steps: &[
            step(1758000000000000, true, 6, 12342857143, None),
            step(1758000000000000, true, 5, 24685714286, None),
            step(1758000000000000, true, 4, 37028571429, None),
            step(1758000000000000, true, 3, 49371428572, None),
            step(1758000000000000, true, 2, 61714285715, None),
            step(1758000000000000, true, 1, 74057142858, None),
            step(1758000000000000, true, 0, 86400000000, None),
            step(1758000000000000, false, 0, 86400000000, Some(12342857143)),
            step(1758012342857142, false, 0, 74057142858, Some(1)),
            step(1758012342857143, true, 0, 86400000000, None),
        ],
    },
];
