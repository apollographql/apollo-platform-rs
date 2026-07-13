// Not every symbol in this shared module is used in every integration test binary.
#![allow(dead_code, unused_imports)]

mod datadog_agent;

pub use datadog_agent::{CapturedSpan, MockDatadogAgent};
