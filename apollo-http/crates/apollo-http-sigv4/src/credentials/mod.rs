//! AWS credential resolution for SigV4 signing.

// Consumed by the SigV4 signing layer added in a follow-up ticket (RR-867).
#![allow(dead_code)]

use std::time::Duration;

mod http_client;
mod provider;
mod source;

/// Credentials are refreshed once their remaining validity falls below this
/// threshold.
pub(crate) const MIN_REMAINING_DURATION: Duration = Duration::from_secs(5 * 60);

/// On a refresh failure, the next attempt is deferred by this interval. Until
/// that interval elapses, the still-valid cached credentials are served.
pub(crate) const RETRY_DURATION: Duration = Duration::from_secs(60);
