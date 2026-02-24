//! Custom processors for test isolation.
//!
//! These processors avoid using `futures_executor::block_on()` which can cause
//! panics when used with libraries that also use `block_on()` (like wiremock).

mod sync_log_processor;

pub(crate) use sync_log_processor::SyncLogProcessor;
