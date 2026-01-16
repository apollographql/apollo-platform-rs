//! Support for [`std::time::Duration`] in configuration.

use std::borrow::Cow;
use std::fmt;

use derive_more::{Deref, From};
use humantime_serde::re::humantime;
use schemars::JsonSchema;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

use apollo_redaction::Redacted;

use crate::Validate;

/// Regex pattern for validating duration strings in JSON Schema.
///
/// Supports: ns, us, µs, ms, s/sec/second, m/min/minute, h/hr/hour, d/day, w/week, M/month, y/year
const DURATION_PATTERN: &str = r"^(\d+\s*(ns|us|µs|ms|s(ec(ond)?s?)?|m(in(ute)?s?)?|h(our|r)?s?|d(ay)?s?|w(eek)?s?|M|months?|y(ear)?s?)\s*)+$";

/// A duration parsed from human-readable format in configuration.
///
/// Supports formats like `30s`, `5m`, `1h30m`, `100ms`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deref, From)]
pub struct Duration(std::time::Duration);

impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", humantime::format_duration(self.0))
    }
}

impl<'de> Deserialize<'de> for Duration {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        humantime::parse_duration(&s)
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid duration '{s}': {e}")))
    }
}

impl Serialize for Duration {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        humantime_serde::serialize(&self.0, serializer)
    }
}

impl JsonSchema for Duration {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Duration")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": DURATION_PATTERN,
            "description": "A duration in human-readable format. Supports units: ns, us/µs, ms, s/sec, m/min, h/hour, d/day, w/week, M/month, y/year.",
            "examples": ["30s", "5m", "1h30m", "100ms", "2d 12h"]
        })
    }
}

impl Validate for Duration {}

impl<R> Validate for Redacted<Duration, R> {}

#[cfg(test)]
mod tests {
    use super::DURATION_PATTERN;
    use humantime_serde::re::humantime;
    use regex::Regex;

    fn pattern() -> Regex {
        Regex::new(DURATION_PATTERN).expect("DURATION_PATTERN should be valid regex")
    }

    /// Asserts that the input matches the pattern AND can be parsed by humantime.
    fn assert_valid(input: &str) {
        let re = pattern();
        assert!(re.is_match(input), "pattern should match '{input}'");
        assert!(
            humantime::parse_duration(input).is_ok(),
            "humantime should parse '{input}'"
        );
    }

    #[test]
    fn pattern_matches_basic_units() {
        // Nanoseconds
        assert_valid("100ns");
        // Microseconds
        assert_valid("50us");
        assert_valid("50µs");
        // Milliseconds
        assert_valid("100ms");
        // Seconds
        assert_valid("30s");
        assert_valid("30sec");
        assert_valid("30second");
        assert_valid("30seconds");
        // Minutes
        assert_valid("5m");
        assert_valid("5min");
        assert_valid("5minute");
        assert_valid("5minutes");
        // Hours
        assert_valid("2h");
        assert_valid("2hr");
        assert_valid("2hrs");
        assert_valid("2hour");
        assert_valid("2hours");
        // Days
        assert_valid("1d");
        assert_valid("1day");
        assert_valid("1days");
        // Weeks
        assert_valid("1w");
        assert_valid("1week");
        assert_valid("1weeks");
        // Months
        assert_valid("1M");
        assert_valid("1month");
        assert_valid("1months");
        // Years
        assert_valid("1y");
        assert_valid("1year");
        assert_valid("1years");
    }

    #[test]
    fn pattern_matches_compound_durations() {
        assert_valid("1h30m");
        assert_valid("2d12h");
        assert_valid("1h 30m");
        assert_valid("2d 12h 30m");
        assert_valid("1year 2months 3days");
    }

    #[test]
    fn pattern_rejects_invalid() {
        let re = pattern();
        assert!(!re.is_match(""));
        assert!(!re.is_match("invalid"));
        assert!(!re.is_match("30")); // number without unit
        assert!(!re.is_match("s30")); // unit before number
        assert!(!re.is_match("30x")); // unknown unit
    }
}
