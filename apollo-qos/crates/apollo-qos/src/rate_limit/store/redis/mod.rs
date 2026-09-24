//! The Redis check service.
//!
//! [`RedisGlobalCheck`] answers global checks with [`GCRA_SCRIPT`], which runs GCRA atomically
//! next to the stored state using the Redis clock. A [`RedisScriptRunner`] is the only
//! client-specific part: it sends the script and returns the reply. Admission decisions never
//! happen in the runner.
//!
//! On Redis Cluster the checks of a batch are grouped by hash slot, and the groups run
//! concurrently; a failed group fails only its own checks. On a single server every check goes
//! in one script call.

use crate::rate_limit::Decision;
use crate::rate_limit::QuotaSnapshot;
use crate::rate_limit::config::MAX_ALLOWANCE_US;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::store::LimitCheck;
use crate::rate_limit::store::Namespace;
use crate::rate_limit::store::ProtocolError;
use crate::rate_limit::store::StoreError;
use crate::rate_limit::telemetry::store::StoreTelemetry;
use bytes::Bytes;
use futures::future::BoxFuture;
use futures::future::join_all;
use std::collections::BTreeMap;
use std::collections::HashSet;
use std::future::Future;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;
use tower::BoxError;
use tower::Service;

#[cfg(feature = "redis-conformance")]
pub mod conformance;
#[cfg(feature = "redis")]
mod redis_rs;
#[cfg(test)]
mod tests;

#[cfg(feature = "redis")]
pub use redis_rs::RedisRsScriptRunner;
#[cfg(feature = "redis")]
pub use redis_rs::RunnerError;
#[cfg(feature = "redis")]
pub(crate) use redis_rs::redis_error_type;

/// The most checks one call may contain.
pub const MAX_CHECKS: usize = 64;

/// Version of the script's argument and stored-state formats.
const FORMAT_VERSION: &str = "1";

/// The Lua source of the GCRA script that [`RedisGlobalCheck`] runs.
pub const GCRA_SCRIPT: &str = include_str!("gcra.lua");

/// A script's reply, in client-independent form.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ScriptReply {
    /// A bulk or simple string.
    Bulk(Bytes),
    /// An array of replies.
    Array(Vec<ScriptReply>),
    /// Any other reply type, such as an integer or nil. The check service rejects it.
    Other,
}

/// Runs [`GCRA_SCRIPT`] over a Redis client.
///
/// Use the client's own script helper, such as redis-rs's `Script` or fred's
/// `Script::evalsha_with_reload`; both already reload the script after `NOSCRIPT`. Never resend
/// the script after any other error, including a timeout, a disconnect or cancellation, because
/// it may already have run and spent quota.
pub trait RedisScriptRunner: Send + Sync + 'static {
    /// Whether the client talks to a Redis Cluster, where keys in different slots cannot share
    /// a script call.
    fn is_cluster(&self) -> bool;

    /// Run [`GCRA_SCRIPT`] with `keys` and `args`, passing the keys unchanged. When
    /// [`Self::is_cluster`] is true, all keys are in one hash slot.
    ///
    /// # Errors
    /// Returns the client's error, boxed with its cause preserved, when the script did not
    /// produce a reply.
    fn run(
        &self,
        keys: Vec<String>,
        args: Vec<Bytes>,
    ) -> impl Future<Output = Result<ScriptReply, BoxError>> + Send;
}

/// A batch of checks the service refuses without contacting Redis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BatchError {
    /// The batch has more than [`MAX_CHECKS`] checks.
    #[error("a batch may contain at most {MAX_CHECKS} rate-limit checks")]
    TooManyChecks,
    /// Two checks in the batch target the same budget.
    #[error("a batch may not check the same budget twice")]
    DuplicateBudget,
}

/// The Redis implementation of the global check service.
///
/// Answers `Vec<LimitCheck>` with one `Result<Decision, StoreError>` per check, in request order.
/// A quota rejection is a successful answer. `Err(StoreError)` means Redis could not answer for
/// that check; it may still have spent quota, and it must not be retried. The service fails as a
/// whole only for a [`BatchError`], before contacting Redis.
///
/// Clones share the runner.
///
/// # Observability
///
/// Each call records one `apollo.qos.rate_limit.store.duration` histogram sample, in seconds,
/// and one `apollo.qos.rate_limit.store` span, from when it is first polled until it completes or
/// is dropped, including every slot group and `NOSCRIPT` recovery. A call that returns a decision
/// for every check, including quota rejections, has no `error.type`. Otherwise `error.type` is
/// that of the call's error, or of the first check in request order without a decision:
/// `unavailable`, `unauthorized`, `timeout`, `protocol`, `cancelled` when the call was dropped,
/// or `_OTHER`, and the span has status Error. Neither carries limit names or classes. Place
/// the service inside its circuit breaker, so that calls the open circuit refuses record
/// nothing.
pub struct RedisGlobalCheck<R> {
    runner: Arc<R>,
    namespace: Namespace,
    telemetry: StoreTelemetry,
}

impl<R> Clone for RedisGlobalCheck<R> {
    fn clone(&self) -> Self {
        Self {
            runner: self.runner.clone(),
            namespace: self.namespace.clone(),
            telemetry: self.telemetry.clone(),
        }
    }
}

impl<R: RedisScriptRunner> RedisGlobalCheck<R> {
    /// Create a check service that stores every budget under `namespace` and runs its script
    /// through `runner`.
    pub fn new(runner: R, namespace: Namespace) -> Self {
        Self {
            runner: Arc::new(runner),
            namespace,
            telemetry: StoreTelemetry::new(),
        }
    }
}

impl<R: RedisScriptRunner> Service<Vec<LimitCheck>> for RedisGlobalCheck<R> {
    type Response = Vec<Result<Decision, StoreError>>;
    type Error = BoxError;
    type Future = BoxFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, checks: Vec<LimitCheck>) -> Self::Future {
        let this = self.clone();
        Box::pin(self.telemetry.measure(async move {
            validate_batch(&checks)?;
            let groups = group_by_slot(&checks, this.runner.is_cluster());
            let replies = join_all(groups.iter().map(|group| {
                let keys = group
                    .iter()
                    .map(|&index| checks[index].key().to_redis_key(&this.namespace))
                    .collect();
                let args = script_args(group.iter().map(|&index| &checks[index]));
                this.runner.run(keys, args)
            }))
            .await;

            let mut results: Vec<Option<Result<Decision, StoreError>>> = vec![None; checks.len()];
            for (group, reply) in groups.iter().zip(replies) {
                let rates = group.iter().map(|&index| checks[index].rate());
                for (&index, result) in group.iter().zip(decode_group(reply, rates)) {
                    results[index] = Some(result);
                }
            }
            Ok(results
                .into_iter()
                .map(|result| result.expect("every check belongs to exactly one group"))
                .collect())
        }))
    }
}

fn validate_batch(checks: &[LimitCheck]) -> Result<(), BatchError> {
    if checks.len() > MAX_CHECKS {
        return Err(BatchError::TooManyChecks);
    }
    let mut budgets = HashSet::with_capacity(checks.len());
    if !checks.iter().all(|check| budgets.insert(check.key())) {
        return Err(BatchError::DuplicateBudget);
    }
    Ok(())
}

/// Indices of the checks for each script call, in request order within each call.
fn group_by_slot(checks: &[LimitCheck], cluster: bool) -> Vec<Vec<usize>> {
    if !cluster {
        return if checks.is_empty() {
            Vec::new()
        } else {
            vec![(0..checks.len()).collect()]
        };
    }
    let mut groups: BTreeMap<u16, Vec<usize>> = BTreeMap::new();
    for (index, check) in checks.iter().enumerate() {
        groups.entry(check.key().slot()).or_default().push(index);
    }
    groups.into_values().collect()
}

fn script_args<'a>(checks: impl Iterator<Item = &'a LimitCheck>) -> Vec<Bytes> {
    let mut args = vec![Bytes::from_static(FORMAT_VERSION.as_bytes())];
    for check in checks {
        args.push(Bytes::from(check.rate().max().to_string()));
        args.push(Bytes::from(check.rate().per_us().to_string()));
    }
    args
}

/// One result per check of a group, given each check's rate. A failed call or malformed reply
/// fails every check in the group.
fn decode_group<'a>(
    reply: Result<ScriptReply, BoxError>,
    rates: impl ExactSizeIterator<Item = &'a RateConfig>,
) -> Vec<Result<Decision, StoreError>> {
    let len = rates.len();
    let error = match reply {
        Ok(ScriptReply::Array(entries)) if entries.len() == len => {
            return entries
                .into_iter()
                .zip(rates)
                .map(|(entry, rate)| decode_entry(entry, rate))
                .collect();
        }
        Ok(_) => StoreError::Protocol(ProtocolError::ReplyShape),
        Err(error) => StoreError::Request(Arc::from(error)),
    };
    vec![Err(error); len]
}

fn decode_entry(entry: ScriptReply, rate: &RateConfig) -> Result<Decision, StoreError> {
    let ScriptReply::Array(fields) = entry else {
        return Err(ProtocolError::UnknownEntry.into());
    };
    let fields = fields
        .iter()
        .map(|field| match field {
            ScriptReply::Bulk(bytes) => Ok(bytes.as_ref()),
            _ => Err(ProtocolError::UnknownEntry),
        })
        .collect::<Result<Vec<_>, _>>()?;
    match fields.as_slice() {
        [b"ok", admitted, remaining, reset_after, retry_after] => {
            let remaining = canonical_decimal(remaining)?;
            let quota = QuotaSnapshot {
                remaining,
                reset_after: Duration::from_micros(canonical_decimal(reset_after)?),
            };
            let retry_after = canonical_decimal(retry_after)?;
            let per = rate.per_us();
            // Every answer spends or lacks at least one unit, so `max` is never left.
            let in_range = remaining < u64::from(rate.max())
                && quota.reset_after <= rate.per()
                && retry_after <= per;
            if !in_range {
                return Err(ProtocolError::InvalidValue.into());
            }
            match (*admitted, retry_after) {
                (b"1", 0) if !quota.reset_after.is_zero() => Ok(Decision::Admitted { quota }),
                (b"0", 1..) if remaining == 0 => Ok(Decision::Rejected {
                    quota,
                    retry_after: Duration::from_micros(retry_after),
                }),
                _ => Err(ProtocolError::InvalidValue.into()),
            }
        }
        [b"error", b"protocol"] => Err(ProtocolError::StoredState.into()),
        _ => Err(ProtocolError::UnknownEntry.into()),
    }
}

/// An unsigned decimal without sign, leading zeroes or exponent, no greater than 2^52-1.
fn canonical_decimal(text: &[u8]) -> Result<u64, ProtocolError> {
    let canonical = !text.is_empty()
        && text.len() <= 16
        && text.iter().all(u8::is_ascii_digit)
        && (text.len() == 1 || text[0] != b'0');
    if !canonical {
        return Err(ProtocolError::InvalidValue);
    }
    let value = std::str::from_utf8(text)
        .ok()
        .and_then(|text| text.parse::<u64>().ok())
        .ok_or(ProtocolError::InvalidValue)?;
    if value > MAX_ALLOWANCE_US {
        return Err(ProtocolError::InvalidValue);
    }
    Ok(value)
}
