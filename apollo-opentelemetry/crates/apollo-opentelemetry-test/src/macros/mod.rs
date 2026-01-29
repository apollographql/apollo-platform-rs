//! Assertion and snapshot macros for telemetry testing.

mod helpers;
mod logs;
mod metrics;
mod traces;

pub use helpers::{extract_test_name, format_attr_not_found, format_type_mismatch};
pub use logs::{
    DynAttributeMatcher, ExpectedAttr, assert_log_with_attrs, find_log, level_to_severity,
    log_attrs_match,
};
pub use metrics::{DynMetricAttributeMatcher, ExpectedMetricAttr, assert_metric_with_attrs};
pub use traces::{DynSpanAttributeMatcher, ExpectedSpanAttr, assert_span_with_attrs};
