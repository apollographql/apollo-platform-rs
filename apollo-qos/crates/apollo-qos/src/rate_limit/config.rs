//! Reusable configuration types for local and global rate limits.
//!
//! Applications embed these types in their own configuration, typically as the values of a named
//! map, and parse them with [`apollo_configuration::parse_yaml`]:
//!
//! ```rust
//! use apollo_configuration::configuration;
//! use apollo_qos::rate_limit::config::LimitConfig;
//! use apollo_qos::rate_limit::config::LimitEntryConfig;
//! use apollo_qos::rate_limit::config::Mode;
//! use std::collections::HashMap;
//!
//! #[configuration]
//! struct ProductConfig {
//!     limits: HashMap<String, LimitEntryConfig>,
//! }
//!
//! let config: ProductConfig = apollo_configuration::parse_yaml(r#"
//!     limits:
//!       burst_guard:
//!         local:
//!           max: 200
//!           per: 1s
//!           max_keys: 100000
//!       per_account:
//!         mode: observe
//!         global:
//!           max: 1000
//!           per: 1s
//!           on_unavailable:
//!             local:
//!               max: 3000
//!               per: 60s
//!               max_keys: 100000
//! "#, &Default::default()).expect("valid configuration");
//!
//! assert_eq!(config.limits["burst_guard"].mode, Mode::Enforce);
//! assert!(matches!(config.limits["per_account"].limit, LimitConfig::Global(_)));
//! ```
//!
//! Store connection settings and the deployment namespace do not belong in limit entries: the
//! store is constructed separately.

use apollo_configuration::ErrorCollector;
use apollo_configuration::configuration;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;
use std::fmt;
use std::time::Duration;

/// The largest `max` a rate accepts.
pub const MAX_BURST: u32 = 1_000_000;

/// The longest `per` a rate accepts: 24 hours.
pub const MAX_PER: Duration = Duration::from_secs(24 * 60 * 60);

/// Bound on `max` multiplied by `per` in microseconds, so GCRA arithmetic stays exact in both
/// integer and double-precision implementations.
pub(crate) const MAX_ALLOWANCE_US: u64 = (1 << 52) - 1;

/// The longest key prefix, in bytes.
pub const MAX_KEY_PREFIX_BYTES: usize = 256;

/// Whether a policy's decisions are enforced or only observed.
#[configuration]
#[derive(Copy, PartialEq, Eq, Hash, Serialize)]
pub enum Mode {
    /// Reject requests that exceed the policy.
    #[config(default)]
    Enforce,
    /// Measure what the policy would decide without rejecting requests.
    Observe,
}

/// A rate: a burst of `max` requests, refilled completely over `per`.
///
/// The sustained rate is `max / per`. For example, `max: 200` and `per: 2s` admit a burst of 200
/// requests and a sustained 100 requests per second.
///
/// [`apollo_configuration::parse_yaml`] and [`RateConfig::new`] reject rates outside the bounds.
/// A rate deserialized another way is checked where it is used: a store check with an
/// out-of-bounds rate fails with [`RateError`] before contacting the store.
#[configuration(validate = validate_rate_config)]
#[derive(PartialEq, Eq, Hash, Serialize)]
pub struct RateConfig {
    /// The largest burst a full allowance admits, from 1 through 1000000.
    #[config(required, range(min = 1, max = 1_000_000))]
    max: u32,

    /// The time needed to refill the entire allowance. A whole number of microseconds, at most
    /// 24 hours.
    #[config(required)]
    per: apollo_configuration::types::Duration,
}

/// Why a rate is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RateError {
    /// `max` is zero or larger than [`MAX_BURST`].
    #[error("`max` must be from 1 through {MAX_BURST}")]
    Max,
    /// `per` is zero, longer than [`MAX_PER`], or not a whole number of microseconds.
    #[error("`per` must be a whole number of microseconds from 1µs through 24h")]
    Per,
    /// `max` multiplied by `per` in microseconds exceeds 2^52-1.
    #[error("`max` multiplied by `per` in microseconds must not exceed {MAX_ALLOWANCE_US}")]
    Allowance,
}

impl RateError {
    /// The configuration field responsible for this error.
    fn field(self) -> &'static str {
        match self {
            Self::Max => "max",
            Self::Per | Self::Allowance => "per",
        }
    }
}

impl RateConfig {
    /// Create a validated rate.
    ///
    /// # Errors
    /// Returns [`RateError`] when `max` or `per` is outside its bounds.
    pub fn new(max: u32, per: Duration) -> Result<Self, RateError> {
        check_rate(max, per)?;
        Ok(Self {
            max,
            per: per.into(),
        })
    }

    /// The largest burst a full allowance admits.
    pub fn max(&self) -> u32 {
        self.max
    }

    /// The time needed to refill the entire allowance.
    pub fn per(&self) -> Duration {
        *self.per
    }

    /// Whether the rate is within the bounds, which the arithmetic relies on.
    pub(crate) fn check(&self) -> Result<(), RateError> {
        check_rate(self.max, *self.per)
    }

    /// `per` in whole microseconds. Exact only for a rate that passes [`RateConfig::check`].
    pub(crate) fn per_us(&self) -> u64 {
        self.per.as_micros() as u64
    }
}

impl fmt::Display for RateConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} per {}", self.max, self.per)
    }
}

fn check_rate(max: u32, per: Duration) -> Result<(), RateError> {
    if max == 0 || max > MAX_BURST {
        return Err(RateError::Max);
    }
    if per.is_zero() || per > MAX_PER || !per.subsec_nanos().is_multiple_of(1_000) {
        return Err(RateError::Per);
    }
    let per_us = per.as_micros() as u64;
    if u64::from(max) * per_us > MAX_ALLOWANCE_US {
        return Err(RateError::Allowance);
    }
    Ok(())
}

fn validate_rate_config(rate: &RateConfig, mut errors: ErrorCollector<'_>) {
    if let Err(error) = rate.check() {
        errors.nest(error.field()).report_simple(error);
    }
}

/// A named limit entry: its scope and rate, plus whether it is enforced or observed.
///
/// In YAML, `mode` sits next to the `local` or `global` wrapper. An omitted mode enforces.
#[configuration]
#[derive(PartialEq, Eq, Serialize)]
pub struct LimitEntryConfig {
    /// Whether this policy rejects requests or only observes what it would decide.
    pub mode: Mode,

    /// The policy's scope and rate.
    #[serde(flatten)]
    #[config(required)]
    pub limit: LimitConfig,
}

/// A limit's scope: one instance or shared across a deployment.
///
/// In YAML this is exactly one of a `local` or a `global` object.
#[configuration]
#[derive(PartialEq, Eq, Serialize)]
#[serde(try_from = "ScopeRepresentation", into = "ScopeRepresentation")]
pub enum LimitConfig {
    /// Counted separately on each instance.
    Local(LocalLimitConfig),
    /// Counted once across every instance sharing the store.
    Global(GlobalLimitConfig),
}

/// The written form of [`LimitConfig`].
///
/// Describing both scopes as optional properties, rather than as alternatives, lets schema
/// validation report problems at the offending field inside the scope that was written.
#[derive(Clone, Deserialize, Serialize, JsonSchema)]
struct ScopeRepresentation {
    /// Counted separately on each instance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "LocalLimitConfig")]
    local: Option<LocalLimitConfig>,
    /// Counted once across every instance sharing the store.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "GlobalLimitConfig")]
    global: Option<GlobalLimitConfig>,
}

/// A limit entry sets both or neither of `local` and `global`.
#[derive(Debug, thiserror::Error)]
#[error("a limit must set exactly one of `local` or `global`")]
struct ScopeError;

impl TryFrom<ScopeRepresentation> for LimitConfig {
    type Error = ScopeError;

    fn try_from(scope: ScopeRepresentation) -> Result<Self, Self::Error> {
        match (scope.local, scope.global) {
            (Some(local), None) => Ok(Self::Local(local)),
            (None, Some(global)) => Ok(Self::Global(global)),
            _ => Err(ScopeError),
        }
    }
}

impl From<LimitConfig> for ScopeRepresentation {
    fn from(limit: LimitConfig) -> Self {
        match limit {
            LimitConfig::Local(local) => Self {
                local: Some(local),
                global: None,
            },
            LimitConfig::Global(global) => Self {
                local: None,
                global: Some(global),
            },
        }
    }
}

impl LimitConfig {
    /// The limit's rate.
    pub fn rate(&self) -> &RateConfig {
        match self {
            Self::Local(local) => &local.rate,
            Self::Global(global) => &global.rate,
        }
    }
}

/// A limit counted separately on each instance.
#[configuration]
#[derive(PartialEq, Eq, Serialize)]
pub struct LocalLimitConfig {
    /// The limit's rate, written as `max` and `per` directly in this object.
    #[serde(flatten)]
    #[config(required)]
    pub rate: RateConfig,

    /// The most client keys this limit retains on one instance, from 1 through 10000000.
    #[config(required, range(min = 1, max = 10_000_000))]
    pub max_keys: u32,
}

/// A limit counted once across every instance sharing the store.
#[configuration(validate = validate_global_limit)]
#[derive(PartialEq, Eq, Serialize)]
pub struct GlobalLimitConfig {
    /// The limit's rate, written as `max` and `per` directly in this object.
    #[serde(flatten)]
    #[config(required)]
    pub rate: RateConfig,

    /// Separates this limit's counters from earlier ones with the same name and rate. At most
    /// 256 bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_prefix: Option<String>,

    /// What this limit does when the store cannot answer.
    #[config(required)]
    pub on_unavailable: OnUnavailableConfig,
}

fn validate_global_limit(global: &GlobalLimitConfig, mut errors: ErrorCollector<'_>) {
    if let Some(prefix) = &global.key_prefix
        && prefix.len() > MAX_KEY_PREFIX_BYTES
    {
        errors
            .nest("key_prefix")
            .report_simple(format_args!("must be at most {MAX_KEY_PREFIX_BYTES} bytes"));
    }
}

/// What a global limit does when the store cannot answer.
///
/// In YAML this is the scalar `allow`, the scalar `deny`, or an object containing `local`.
#[configuration]
#[derive(PartialEq, Eq, Serialize)]
pub enum OnUnavailableConfig {
    /// Admit this limit's check without enforcing its global budget.
    Allow,
    /// Reject with a store-unavailable reason.
    Deny,
    /// Check a separate budget on this instance for the same client key.
    ///
    /// Each instance has its own fallback budget, so while the store is unavailable a client
    /// can be admitted up to the fallback's rate on every instance: size it for the number of
    /// instances you run, including any overlap during a rollout. The budget is kept across
    /// outages and changes of the global rate; changing the fallback's own rate starts a new
    /// one.
    Local(LocalFallbackConfig),
}

/// A per-instance budget used while the store cannot answer.
#[configuration]
#[derive(PartialEq, Eq, Serialize)]
pub struct LocalFallbackConfig {
    /// The fallback's rate, written as `max` and `per` directly in this object.
    #[serde(flatten)]
    #[config(required)]
    pub rate: RateConfig,

    /// The most client keys this fallback retains on one instance, from 1 through 10000000.
    #[config(required, range(min = 1, max = 10_000_000))]
    pub max_keys: u32,
}

/// Bounds on the rate-limit state an instance retains. Each mode has its own pool with these
/// bounds.
#[configuration]
#[derive(Copy, PartialEq, Eq, Serialize)]
pub struct StateLimits {
    /// The most budget generations (distinct limit and rate combinations) retained per mode,
    /// from 1 through 65536.
    #[config(required, range(min = 1, max = 65_536))]
    pub max_generations: u32,

    /// The most local and fallback keys reserved per mode, summed over every map's `max_keys`,
    /// from 1 through 10000000.
    #[config(required, range(min = 1, max = 10_000_000))]
    pub max_total_keys: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use apollo_configuration::parse_yaml;

    /// The messages of every validation error for `yaml`.
    fn state_limits_errors(yaml: &str) -> Vec<String> {
        let error =
            parse_yaml::<StateLimits>(yaml, &Default::default()).expect_err("should be invalid");
        miette::Diagnostic::related(&error)
            .into_iter()
            .flatten()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn state_limits_have_no_defaults_and_bounded_values() {
        assert_eq!(
            state_limits_errors("{ max_generations: 1024 }"),
            [r#""max_total_keys" is a required property"#]
        );
        assert_eq!(
            state_limits_errors("{ max_generations: 65537, max_total_keys: 10000001 }"),
            [
                "65537 is greater than the maximum of 65536",
                "10000001 is greater than the maximum of 10000000",
            ]
        );
        let limits: StateLimits = parse_yaml(
            "{ max_generations: 65536, max_total_keys: 10000000 }",
            &Default::default(),
        )
        .unwrap();
        assert_eq!(limits.max_generations, 65_536);
        assert_eq!(limits.max_total_keys, 10_000_000);
    }

    #[test]
    fn state_limits_json_schema() {
        insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<StateLimits>());
    }
}
