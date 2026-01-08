//! Log processing utilities.

mod rate_limited;

pub use rate_limited::{
    RateLimitedLogProcessor, build_batch_log_processor, build_rate_limited_log_processor,
};
