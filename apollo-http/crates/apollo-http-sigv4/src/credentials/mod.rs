//! AWS credential resolution for SigV4 signing.

use std::time::Duration;

mod http_client;
mod provider;

pub(crate) use provider::AwsCredentialsProvider;

/// Credentials are refreshed once their remaining validity falls below this
/// threshold.
pub(crate) const MIN_REMAINING_DURATION: Duration = Duration::from_secs(5 * 60);

/// On a refresh failure, the next attempt is deferred by this interval. Until
/// that interval elapses, the still-valid cached credentials are served.
pub(crate) const RETRY_DURATION: Duration = Duration::from_secs(60);
