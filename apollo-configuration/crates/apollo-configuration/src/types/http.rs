//! Support for HTTP types in configuration.

use std::borrow::Cow;

use derive_more::{Deref, Display, From};
use schemars::JsonSchema;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

use apollo_redaction::Redacted;

use crate::Validate;

// =============================================================================
// HeaderName
// =============================================================================

/// An HTTP header name parsed from configuration.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct HeaderName(http::HeaderName);

impl<'de> Deserialize<'de> for HeaderName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::HeaderName>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid header name '{s}': {e}")))
    }
}

impl Serialize for HeaderName {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.as_str().serialize(serializer)
    }
}

impl JsonSchema for HeaderName {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("HeaderName")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Validate for HeaderName {}

impl<R> Validate for Redacted<HeaderName, R> {}

// =============================================================================
// HeaderValue
// =============================================================================

/// An HTTP header value parsed from configuration.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deref, From)]
pub struct HeaderValue(http::HeaderValue);

impl<'de> Deserialize<'de> for HeaderValue {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        http::HeaderValue::from_str(&s)
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid header value '{s}': {e}")))
    }
}

impl Serialize for HeaderValue {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0
            .to_str()
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

impl JsonSchema for HeaderValue {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("HeaderValue")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Validate for HeaderValue {}

impl<R> Validate for Redacted<HeaderValue, R> {}

// =============================================================================
// Method
// =============================================================================

/// An HTTP method parsed from configuration.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct Method(http::Method);

impl<'de> Deserialize<'de> for Method {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::Method>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid HTTP method '{s}': {e}")))
    }
}

impl Serialize for Method {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.as_str().serialize(serializer)
    }
}

impl JsonSchema for Method {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Method")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Validate for Method {}

impl<R> Validate for Redacted<Method, R> {}

// =============================================================================
// Uri
// =============================================================================

/// An HTTP URI parsed from configuration.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct Uri(http::Uri);

impl<'de> Deserialize<'de> for Uri {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<http::Uri>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid URI '{s}': {e}")))
    }
}

impl Serialize for Uri {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.to_string().serialize(serializer)
    }
}

impl JsonSchema for Uri {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Uri")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        String::json_schema(generator)
    }
}

impl Validate for Uri {}

impl<R> Validate for Redacted<Uri, R> {}
