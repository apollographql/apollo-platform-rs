//! Support for IP address types in configuration.

use std::borrow::Cow;

use derive_more::{Deref, Display, From};
use schemars::JsonSchema;
use serde::de::Deserializer;
use serde::{Deserialize, Serialize};

use apollo_redaction::Redacted;

use crate::Validate;

// =============================================================================
// IpAddr
// =============================================================================

/// An IP address (v4 or v6) parsed from configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct IpAddr(std::net::IpAddr);

impl<'de> Deserialize<'de> for IpAddr {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<std::net::IpAddr>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid IP address '{s}': {e}")))
    }
}

impl Serialize for IpAddr {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.to_string().serialize(serializer)
    }
}

impl JsonSchema for IpAddr {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("IpAddr")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        std::net::IpAddr::json_schema(generator)
    }
}

impl Validate for IpAddr {}

impl<R> Validate for Redacted<IpAddr, R> {}

// =============================================================================
// Ipv4Addr
// =============================================================================

/// An IPv4 address parsed from configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct Ipv4Addr(std::net::Ipv4Addr);

impl<'de> Deserialize<'de> for Ipv4Addr {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<std::net::Ipv4Addr>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid IPv4 address '{s}': {e}")))
    }
}

impl Serialize for Ipv4Addr {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.to_string().serialize(serializer)
    }
}

impl JsonSchema for Ipv4Addr {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Ipv4Addr")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        std::net::Ipv4Addr::json_schema(generator)
    }
}

impl Validate for Ipv4Addr {}

impl<R> Validate for Redacted<Ipv4Addr, R> {}

// =============================================================================
// Ipv6Addr
// =============================================================================

/// An IPv6 address parsed from configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deref, From, Display)]
pub struct Ipv6Addr(std::net::Ipv6Addr);

impl<'de> Deserialize<'de> for Ipv6Addr {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        s.parse::<std::net::Ipv6Addr>()
            .map(Self)
            .map_err(|e| serde::de::Error::custom(format!("invalid IPv6 address '{s}': {e}")))
    }
}

impl Serialize for Ipv6Addr {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.0.to_string().serialize(serializer)
    }
}

impl JsonSchema for Ipv6Addr {
    fn schema_name() -> Cow<'static, str> {
        Cow::Borrowed("Ipv6Addr")
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        std::net::Ipv6Addr::json_schema(generator)
    }
}

impl Validate for Ipv6Addr {}

impl<R> Validate for Redacted<Ipv6Addr, R> {}
