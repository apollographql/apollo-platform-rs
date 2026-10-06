//! The seam between a rate limiter and a shared store.
//!
//! A check service answers one question: for these global checks, what does GCRA decide,
//! atomically? It is a Tower service taking every global check of a request in one call:
//!
//! ```text
//! Service<Vec<LimitCheck>, Response = Vec<Result<Decision, StoreError>>, Error = BoxError>
//! ```
//!
//! The response has one entry per check, in request order. `Ok` carries a quota decision,
//! including a rejection. `Err(StoreError)` means the store could not answer for that check. The
//! service returns a top-level error only when it could not attempt any check.

use crate::rate_limit::Decision;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use std::error::Error;
use std::fmt;
use std::future::Ready;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use tower::BoxError;
use tower::Service;

pub mod key;
pub mod redis;

pub use key::ClientKey;
pub use key::IdentityError;
pub use key::Namespace;
pub use key::ScopedLimitName;
pub use key::StoreKey;

/// One global budget to check: its limit name, stored identity and rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitCheck {
    name: ScopedLimitName,
    key: StoreKey,
    rate: RateConfig,
}

impl LimitCheck {
    /// Describe a check of the budget identified by `mode`, `name`, `key_prefix`, `rate` and the
    /// client `key`.
    ///
    /// # Errors
    /// Returns [`IdentityError::Rate`] when `rate` is outside its bounds, which is possible only
    /// for a rate deserialized without validation, and [`IdentityError::KeyPrefix`] when
    /// `key_prefix` is longer than 256 bytes.
    pub fn new(
        mode: Mode,
        name: ScopedLimitName,
        key_prefix: Option<&str>,
        rate: RateConfig,
        key: &ClientKey,
    ) -> Result<Self, IdentityError> {
        let key = StoreKey::new(mode, &name, key_prefix, &rate, key)?;
        Ok(Self { name, key, rate })
    }

    /// The limit this check belongs to.
    pub fn name(&self) -> &ScopedLimitName {
        &self.name
    }

    /// The budget's stored identity.
    pub fn key(&self) -> &StoreKey {
        &self.key
    }

    /// The budget's rate.
    pub fn rate(&self) -> &RateConfig {
        &self.rate
    }
}

/// The store could not answer for one check.
///
/// A failed request may still have spent quota: the store can apply a check and then lose its
/// reply. Callers apply the limit's unavailable policy and must not retry the check.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum StoreError {
    /// The request to the store failed. The cause is available through [`Error::source`] for
    /// classification by downcasting.
    Request(Arc<dyn Error + Send + Sync>),
    /// The store's reply, or the state it holds, is malformed.
    Protocol(ProtocolError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Request(_) => f.write_str("the rate-limit store request failed"),
            Self::Protocol(error) => write!(f, "rate-limit store protocol error: {error}"),
        }
    }
}

impl Error for StoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Request(cause) => Some(cause.as_ref()),
            Self::Protocol(error) => Some(error),
        }
    }
}

impl From<ProtocolError> for StoreError {
    fn from(error: ProtocolError) -> Self {
        Self::Protocol(error)
    }
}

/// What was malformed in a store's reply or state. Never contains keys or stored values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ProtocolError {
    /// The reply did not have one entry per check.
    #[error("the reply does not have one entry per check")]
    ReplyShape,
    /// A reply entry had an unknown form or tag.
    #[error("a reply entry has an unknown form")]
    UnknownEntry,
    /// A reply entry held a value that is not canonical, out of range or inconsistent.
    #[error("a reply entry holds an invalid value")]
    InvalidValue,
    /// The store found malformed state, or state inconsistent with its clock, for this budget.
    /// The state was left unchanged.
    #[error("the stored budget state is malformed or inconsistent with the store clock")]
    StoredState,
}

/// A check service for applications whose limits are all local.
///
/// Every call fails with [`NoStoreError`], so a global limit checked against it applies its
/// unavailable policy.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoStore;

/// [`NoStore`] was asked to check a global limit.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("no rate-limit store is configured")]
pub struct NoStoreError;

impl Service<Vec<LimitCheck>> for NoStore {
    type Response = Vec<Result<Decision, StoreError>>;
    type Error = BoxError;
    type Future = Ready<Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, _checks: Vec<LimitCheck>) -> Self::Future {
        std::future::ready(Err(NoStoreError.into()))
    }
}
