//! Support for HTTP types in configuration.
//!
//! HTTP types are re-exported so users don't need to add the http crate
//! to their Cargo.toml.

use crate::Validate;

// Re-export http types
pub use http::HeaderName;
pub use http::HeaderValue;
pub use http::Method;
pub use http::Uri;

impl Validate for HeaderName {}
impl Validate for HeaderValue {}
impl Validate for Method {}
impl Validate for Uri {}

/// Serde helper for [`HeaderName`].
pub mod header_name {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(header: &http::HeaderName, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        header.as_str().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<http::HeaderName, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::HeaderName>()
            .map_err(|e| serde::de::Error::custom(format!("invalid header name: {e}")))
    }
}

/// Serde helper for [`HeaderValue`].
pub mod header_value {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(header: &http::HeaderValue, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        header
            .to_str()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<http::HeaderValue, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        http::HeaderValue::from_str(&s)
            .map_err(|e| serde::de::Error::custom(format!("invalid header value: {e}")))
    }
}

/// Serde helper for [`Method`].
pub mod method {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(method: &http::Method, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        method.as_str().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<http::Method, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::Method>()
            .map_err(|e| serde::de::Error::custom(format!("invalid HTTP method: {e}")))
    }
}

/// Serde helper for [`Uri`].
pub mod uri {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S>(uri: &http::Uri, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        uri.to_string().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<http::Uri, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::Uri>()
            .map_err(|e| serde::de::Error::custom(format!("invalid URI: {e}")))
    }
}
