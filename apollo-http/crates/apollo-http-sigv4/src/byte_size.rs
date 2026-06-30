//! Human-readable byte size for configuration fields.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use apollo_configuration::Validate;
use schemars::JsonSchema;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

/// A byte count that can be written as an integer or a human-readable string in
/// configuration.
///
/// Accepted suffixes (case-insensitive):
///
/// | Suffix | Meaning        |
/// |--------|----------------|
/// | `B`    | bytes          |
/// | `KiB`  | kibibytes (2¹⁰)|
/// | `MiB`  | mebibytes (2²⁰)|
/// | `GiB`  | gibibytes (2³⁰)|
/// | `TiB`  | tebibytes (2⁴⁰)|
/// | `KB`   | kilobytes (10³)|
/// | `MB`   | megabytes (10⁶)|
/// | `GB`   | gigabytes (10⁹)|
/// | `TB`   | terabytes (10¹²)|
///
/// Whitespace between the number and suffix is optional.
///
/// # Example
///
/// All of the following are equivalent:
/// - `65536`
/// - `"65536"`
/// - `"64 KiB"`
/// - `"64KiB"`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ByteSize(pub(crate) u64);

impl ByteSize {
    /// Returns the byte count as a plain `u64`.
    pub(crate) fn as_u64(self) -> u64 {
        self.0
    }
}

/// Parse error returned by [`ByteSize::from_str`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParseByteSizeError(String);

impl fmt::Display for ParseByteSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid byte size {:?}: expected an integer (e.g. 65536) or a value with a \
             suffix (e.g. \"64 KiB\", \"1 MiB\"). Accepted suffixes: B, KiB, MiB, GiB, TiB, \
             KB, MB, GB, TB",
            self.0
        )
    }
}

impl std::error::Error for ParseByteSizeError {}

impl FromStr for ByteSize {
    type Err = ParseByteSizeError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        // Fast path: a bare integer with no suffix.
        if let Ok(n) = s.parse::<u64>() {
            return Ok(ByteSize(n));
        }

        // Split into numeric prefix and suffix. The suffix starts at the first
        // alphabetic character after optional leading digits.
        let split_pos = s
            .find(|c: char| c.is_alphabetic())
            .ok_or_else(|| ParseByteSizeError(s.to_owned()))?;
        let (num_part, suffix_part) = s.split_at(split_pos);
        let num: u64 = num_part
            .trim()
            .parse()
            .map_err(|_| ParseByteSizeError(s.to_owned()))?;
        let suffix = suffix_part.trim();

        let multiplier: u64 = match suffix.to_ascii_lowercase().as_str() {
            "b" => 1,
            "kib" => 1024,
            "mib" => 1024 * 1024,
            "gib" => 1024 * 1024 * 1024,
            "tib" => 1024 * 1024 * 1024 * 1024,
            "kb" => 1_000,
            "mb" => 1_000_000,
            "gb" => 1_000_000_000,
            "tb" => 1_000_000_000_000,
            _ => return Err(ParseByteSizeError(s.to_owned())),
        };

        num.checked_mul(multiplier)
            .map(ByteSize)
            .ok_or_else(|| ParseByteSizeError(s.to_owned()))
    }
}

impl fmt::Display for ByteSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0;
        // Display in the largest exact IEC binary unit if the value is a
        // non-zero clean multiple; otherwise fall back to raw bytes.
        if n > 0 {
            for (divisor, suffix) in [
                (1024u64 * 1024 * 1024 * 1024, "TiB"),
                (1024 * 1024 * 1024, "GiB"),
                (1024 * 1024, "MiB"),
                (1024, "KiB"),
            ] {
                if n.is_multiple_of(divisor) {
                    return write!(f, "{} {suffix}", n / divisor);
                }
            }
        }
        write!(f, "{n} B")
    }
}

impl<'de> Deserialize<'de> for ByteSize {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        // Accept either an integer or a human-readable string.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Int(u64),
            Str(String),
        }

        match Raw::deserialize(deserializer)? {
            Raw::Int(n) => Ok(ByteSize(n)),
            Raw::Str(s) => s.parse().map_err(serde::de::Error::custom),
        }
    }
}

impl Serialize for ByteSize {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_u64(self.0)
    }
}

impl JsonSchema for ByteSize {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("ByteSize")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        // Accept either an integer number of bytes or a human-readable string
        // such as "64 KiB" or "1 MiB". The schema uses oneOf so that JSON
        // Schema validators accept both forms.
        let int_schema = u64::json_schema(generator);
        let str_schema = String::json_schema(generator);
        schemars::json_schema!({
            "oneOf": [int_schema, str_schema],
            "description": "A byte count as a plain integer (e.g. 65536) or a human-readable \
                            string with a suffix (e.g. \"64 KiB\", \"1 MiB\"). \
                            Accepted suffixes: B, KiB, MiB, GiB, TiB, KB, MB, GB, TB."
        })
    }
}

impl Validate for ByteSize {}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> u64 {
        s.parse::<ByteSize>().expect("should parse").as_u64()
    }

    fn reject(s: &str) {
        s.parse::<ByteSize>()
            .expect_err(&format!("{s:?} should be rejected"));
    }

    #[test]
    fn integer_string() {
        assert_eq!(parse("65536"), 65_536);
        assert_eq!(parse("0"), 0);
        assert_eq!(parse("1048576"), 1_048_576);
    }

    #[test]
    fn iec_binary_suffixes() {
        assert_eq!(parse("1 KiB"), 1_024);
        assert_eq!(parse("64 KiB"), 65_536);
        assert_eq!(parse("1 MiB"), 1_048_576);
        assert_eq!(parse("2 GiB"), 2 * 1024 * 1024 * 1024);
        assert_eq!(parse("1 TiB"), 1024u64 * 1024 * 1024 * 1024);
        assert_eq!(parse("1 B"), 1);
    }

    #[test]
    fn si_decimal_suffixes() {
        assert_eq!(parse("1 KB"), 1_000);
        assert_eq!(parse("1 MB"), 1_000_000);
        assert_eq!(parse("1 GB"), 1_000_000_000);
        assert_eq!(parse("1 TB"), 1_000_000_000_000);
    }

    #[test]
    fn suffix_without_space() {
        assert_eq!(parse("64KiB"), 65_536);
        assert_eq!(parse("1MiB"), 1_048_576);
    }

    #[test]
    fn case_insensitive_suffix() {
        assert_eq!(parse("64kib"), 65_536);
        assert_eq!(parse("1mib"), 1_048_576);
        assert_eq!(parse("1MIB"), 1_048_576);
    }

    #[test]
    fn unknown_suffix_rejected() {
        reject("64 PiB"); // not in the supported list
        reject("64 XB");
        reject("64 bytes");
        reject("hello");
    }

    #[test]
    fn display_rounds_to_iec() {
        assert_eq!(ByteSize(65_536).to_string(), "64 KiB");
        assert_eq!(ByteSize(1_048_576).to_string(), "1 MiB");
        assert_eq!(ByteSize(1_000).to_string(), "1000 B");
        assert_eq!(ByteSize(0).to_string(), "0 B");
    }
}
