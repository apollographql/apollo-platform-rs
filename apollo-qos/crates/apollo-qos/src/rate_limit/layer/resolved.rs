//! The limits an application's callback returns for one request.

use crate::rate_limit::config::LimitConfig;
use crate::rate_limit::layer::MetricClasses;
use crate::rate_limit::layer::RejectionKind;
use crate::rate_limit::store::ClientKey;
use crate::rate_limit::store::ScopedLimitName;

/// One limit that applies to a request, with its budget identity and rate already chosen.
///
/// The layer counts the request against the budget of `key` for the limit `name`. A local
/// limit's budget lives on this instance; a global limit's budget lives in the store. The name
/// must be stable: the same name and rate keep finding the same budget on later requests.
#[derive(Debug, Clone)]
pub struct ResolvedLimit {
    pub(crate) name: ScopedLimitName,
    pub(crate) key: ClientKey,
    pub(crate) limit: LimitConfig,
    pub(crate) classes: MetricClasses,
    pub(crate) rejection_kind: RejectionKind,
}

impl ResolvedLimit {
    /// Count requests against `key`'s budget for the limit `name`, with the scope and rate of
    /// `limit`. Its metrics carry `classes`, and an exhausted budget is reported as
    /// `rejection_kind`.
    pub fn new(
        name: ScopedLimitName,
        key: ClientKey,
        limit: LimitConfig,
        classes: MetricClasses,
        rejection_kind: RejectionKind,
    ) -> Self {
        Self {
            name,
            key,
            limit,
            classes,
            rejection_kind,
        }
    }
}
