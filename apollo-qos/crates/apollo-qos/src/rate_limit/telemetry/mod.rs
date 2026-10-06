//! The metrics and spans rate-limit layers record.

pub(crate) mod decision;
pub(crate) mod recording;
pub(crate) mod state;
pub(crate) mod store;

const POLICY_CLASS_ATTR: &str = "apollo.qos.rate_limit.policy_class";
const RATE_CLASS_ATTR: &str = "apollo.qos.rate_limit.rate_class";
const SCOPE_ATTR: &str = "apollo.qos.rate_limit.scope";
const REASON_ATTR: &str = "apollo.qos.rate_limit.reason";
const ERROR_CODE_ATTR: &str = "apollo.qos.rate_limit.error.code";
const ERROR_TYPE_ATTR: &str = "error.type";

/// The value of an attribute for an error without a registered value.
const OTHER: &str = "_OTHER";
