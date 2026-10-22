//! Support for [`bytesize::ByteSize`] in configuration.

use std::borrow::Cow;

use derive_more::{Deref, Display, From, FromStr};
use schemars::JsonSchema;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize, Serializer};

use crate::Validate;

/// A size in bytes, written as a byte count or a human-readable string in configuration.
///
/// Supports formats like `1048576`, `512KiB`, `10 MiB`, and `1.5GB`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Deref, From, FromStr, Display,
)]
pub struct ByteSize(bytesize::ByteSize);

// Using a custom Deserialize because the one for `bytesize::ByteSize` does not report error
// details on parse failures.
impl<'de> Deserialize<'de> for ByteSize {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct Visitor;

        impl serde::de::Visitor<'_> for Visitor {
            type Value = ByteSize;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a byte count or a size string such as `10MiB`")
            }

            fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<Self::Value, E> {
                Ok(ByteSize(bytesize::ByteSize::b(value)))
            }

            fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<Self::Value, E> {
                u64::try_from(value)
                    .map(|value| ByteSize(bytesize::ByteSize::b(value)))
                    .map_err(E::custom)
            }

            fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Self::Value, E> {
                value.parse().map_err(E::custom)
            }
        }

        deserializer.deserialize_any(Visitor)
    }
}

// Using a custom Serialize because the one for `bytesize::ByteSize` is imprecise.
// This one uses a rounded unit format if it will round-trip exactly, otherwise it just uses the
// byte count.
impl Serialize for ByteSize {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let rounded = self.to_string();
        if rounded
            .parse::<Self>()
            .is_ok_and(|rounded| rounded == *self)
        {
            serializer.serialize_str(&rounded)
        } else {
            serializer.serialize_u64(self.0.as_u64())
        }
    }
}

impl JsonSchema for ByteSize {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("ByteSize")
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A size in bytes, as an integer byte count or a string with a unit.",
            "examples": ["512KiB", "10 MiB", "1.5GB"],
            "anyOf": [
                { "type": "integer", "minimum": 0 },
                { "type": "string" }
            ]
        })
    }
}

impl Validate for ByteSize {}
