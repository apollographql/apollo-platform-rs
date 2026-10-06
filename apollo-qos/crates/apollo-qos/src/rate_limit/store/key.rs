//! The canonical identity of a shared budget and its version-one store key.
//!
//! A budget is identified by its mode, the store namespace, the scoped limit name, an optional key
//! prefix, the exact rate and the client key. The store key encodes every part reversibly, so
//! distinct identities never collide:
//!
//! ```text
//! rl1:<mode>:<E(namespace)>:<E(scoped name)>:<E(key prefix) or ->:m<max>p<per_us>:{<E(client key)>}
//! ```
//!
//! `E(bytes)` is `x` followed by lowercase hexadecimal for every byte, and an absent key prefix is
//! `-`. The mode is `e` (enforce) or `o` (observe). Only the client key forms the Redis Cluster
//! hash tag, so changing any other part separates the budget without moving it to another slot.
//!
//! The encoding is reversible, not secret: stored keys reveal client keys and must be protected
//! like them.

use crate::rate_limit::config::MAX_KEY_PREFIX_BYTES;
use crate::rate_limit::config::Mode;
use crate::rate_limit::config::RateConfig;
use crate::rate_limit::config::RateError;
use apollo_redaction::Redacted;
use bytes::Bytes;
use std::fmt;
use std::fmt::Write as _;
use std::hash::Hash;
use std::hash::Hasher;
use std::sync::Arc;

/// The longest scoped limit name, in bytes.
pub const MAX_NAME_BYTES: usize = 2048;

/// The longest client key, in bytes.
pub const MAX_CLIENT_KEY_BYTES: usize = 1024;

/// The longest store namespace, in bytes.
pub const MAX_NAMESPACE_BYTES: usize = 256;

/// Number of Redis Cluster hash slots.
const CLUSTER_SLOTS: u16 = 16384;

/// A part of a budget identity that is invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum IdentityError {
    /// The rate is outside its bounds, for example after deserializing it without validation.
    #[error(transparent)]
    Rate(#[from] RateError),
    /// The scoped limit name is empty or longer than [`MAX_NAME_BYTES`].
    #[error("a scoped limit name must be 1 to {MAX_NAME_BYTES} bytes")]
    Name,
    /// The client key is longer than [`MAX_CLIENT_KEY_BYTES`].
    #[error("a client key must be at most {MAX_CLIENT_KEY_BYTES} bytes")]
    ClientKey,
    /// The key prefix is longer than [`MAX_KEY_PREFIX_BYTES`].
    #[error("a key prefix must be at most {MAX_KEY_PREFIX_BYTES} bytes")]
    KeyPrefix,
    /// The namespace is empty or longer than [`MAX_NAMESPACE_BYTES`].
    #[error("a store namespace must be 1 to {MAX_NAMESPACE_BYTES} bytes")]
    Namespace,
}

/// A stable, nonempty name for one limit policy, unique within its application.
///
/// The same name keeps finding the same budgets across configuration reloads.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ScopedLimitName {
    name: Arc<str>,
    /// `E(name)`, encoded once rather than for every check.
    encoded: Arc<str>,
}

impl ScopedLimitName {
    /// Create a name from 1 to [`MAX_NAME_BYTES`] bytes of text.
    ///
    /// # Errors
    /// Returns [`IdentityError::Name`] for an empty or oversized name.
    pub fn new(name: impl Into<Arc<str>>) -> Result<Self, IdentityError> {
        let name = name.into();
        if name.is_empty() || name.len() > MAX_NAME_BYTES {
            return Err(IdentityError::Name);
        }
        let encoded = encode(name.as_bytes()).into();
        Ok(Self { name, encoded })
    }

    /// The name's text.
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl fmt::Debug for ScopedLimitName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&*self.name, f)
    }
}

/// Whose budget a check counts against: an account, a client address, or the name of a
/// downstream service. Any bytes, including none, up to [`MAX_CLIENT_KEY_BYTES`].
///
/// Client keys can identify people, so their `Debug` output is redacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientKey(Redacted<Bytes>);

impl ClientKey {
    /// Create a client key.
    ///
    /// # Errors
    /// Returns [`IdentityError::ClientKey`] for an oversized key.
    pub fn new(key: impl Into<Bytes>) -> Result<Self, IdentityError> {
        let key = key.into();
        if key.len() > MAX_CLIENT_KEY_BYTES {
            return Err(IdentityError::ClientKey);
        }
        Ok(Self(Redacted::new(key)))
    }
}

impl Hash for ClientKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.unredact().hash(state);
    }
}

/// The deployment namespace a store applies to every key it writes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Namespace {
    /// `E(namespace)`, encoded once rather than for every key.
    encoded: Arc<str>,
}

impl Namespace {
    /// Create a namespace of 1 to [`MAX_NAMESPACE_BYTES`] bytes.
    ///
    /// # Errors
    /// Returns [`IdentityError::Namespace`] for an empty or oversized namespace.
    pub fn new(namespace: impl Into<Bytes>) -> Result<Self, IdentityError> {
        let namespace = namespace.into();
        if namespace.is_empty() || namespace.len() > MAX_NAMESPACE_BYTES {
            return Err(IdentityError::Namespace);
        }
        Ok(Self {
            encoded: encode(&namespace).into(),
        })
    }
}

/// The identity of one shared budget, without the store's namespace.
///
/// [`StoreKey::to_redis_key`] turns it into the stored key. Its `Debug` output shows only the
/// hash slot, because the key contains the client key.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct StoreKey {
    mode: Mode,
    /// Everything after the namespace, starting with its separator.
    suffix: String,
    slot: u16,
}

impl StoreKey {
    pub(crate) fn new(
        mode: Mode,
        name: &ScopedLimitName,
        key_prefix: Option<&str>,
        rate: &RateConfig,
        key: &ClientKey,
    ) -> Result<Self, IdentityError> {
        rate.check()?;
        check_key_prefix(key_prefix)?;
        let client = key.0.unredact();
        let prefix_len = key_prefix.map_or(1, |prefix| 1 + 2 * prefix.len());
        // The rate needs at most 7 + 12 digits, plus the separators and braces around the tag.
        let mut suffix =
            String::with_capacity(name.encoded.len() + prefix_len + 2 * client.len() + 32);
        suffix.push(':');
        suffix.push_str(&name.encoded);
        suffix.push(':');
        match key_prefix {
            Some(prefix) => encode_into(&mut suffix, prefix.as_bytes()),
            None => suffix.push('-'),
        }
        write!(suffix, ":m{}p{}:{{", rate.max(), rate.per_us())
            .expect("writing to a String cannot fail");
        let tag_start = suffix.len();
        encode_into(&mut suffix, client);
        let slot = cluster_slot(&suffix.as_bytes()[tag_start..]);
        suffix.push('}');
        Ok(Self { mode, suffix, slot })
    }

    /// The complete key, including `namespace`, that the store reads and writes.
    pub fn to_redis_key(&self, namespace: &Namespace) -> String {
        let mode = match self.mode {
            Mode::Enforce => "rl1:e:",
            Mode::Observe => "rl1:o:",
        };
        let mut key =
            String::with_capacity(mode.len() + namespace.encoded.len() + self.suffix.len());
        key.push_str(mode);
        key.push_str(&namespace.encoded);
        key.push_str(&self.suffix);
        key
    }

    /// The Redis Cluster hash slot of the stored key, for any namespace.
    pub(crate) fn slot(&self) -> u16 {
        self.slot
    }
}

impl fmt::Debug for StoreKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoreKey")
            .field("slot", &self.slot)
            .finish_non_exhaustive()
    }
}

/// Whether `key_prefix` fits in a store key.
pub(crate) fn check_key_prefix(key_prefix: Option<&str>) -> Result<(), IdentityError> {
    if key_prefix.is_some_and(|prefix| prefix.len() > MAX_KEY_PREFIX_BYTES) {
        return Err(IdentityError::KeyPrefix);
    }
    Ok(())
}

/// `x` followed by lowercase hexadecimal for every byte.
fn encode(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(1 + 2 * bytes.len());
    encode_into(&mut encoded, bytes);
    encoded
}

/// Append `x` followed by lowercase hexadecimal for every byte.
fn encode_into(buffer: &mut String, bytes: &[u8]) {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    buffer.push('x');
    for byte in bytes {
        buffer.push(char::from(DIGITS[usize::from(byte >> 4)]));
        buffer.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
}

/// The Redis Cluster slot for a hash tag: CRC-16/XMODEM modulo 16384.
fn cluster_slot(tag: &[u8]) -> u16 {
    let crc = tag.iter().fold(0u16, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |crc, _| {
            if crc & 0x8000 == 0 {
                crc << 1
            } else {
                (crc << 1) ^ 0x1021
            }
        })
    });
    crc % CLUSTER_SLOTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn rate(max: u32, per: Duration) -> RateConfig {
        RateConfig::new(max, per).unwrap()
    }

    fn key(
        mode: Mode,
        name: &str,
        prefix: Option<&str>,
        rate: &RateConfig,
        client: &[u8],
    ) -> String {
        let name = ScopedLimitName::new(name).unwrap();
        let client = ClientKey::new(Bytes::copy_from_slice(client)).unwrap();
        let namespace = Namespace::new("d").unwrap();
        StoreKey::new(mode, &name, prefix, rate, &client)
            .unwrap()
            .to_redis_key(&namespace)
    }

    #[test]
    fn golden_keys() {
        let three_per_second = rate(3, Duration::from_secs(1));
        let cases = [
            // Namespace `d`, limit `s`, no prefix, 3 per second and client `u`: the smallest key
            // with every part present, as used in the documentation.
            (
                Mode::Enforce,
                "s",
                None,
                b"u".as_slice(),
                "rl1:e:x64:x73:-:m3p1000000:{x75}",
            ),
            (
                Mode::Observe,
                "s",
                None,
                b"u",
                "rl1:o:x64:x73:-:m3p1000000:{x75}",
            ),
            (
                Mode::Enforce,
                "s",
                None,
                b"",
                "rl1:e:x64:x73:-:m3p1000000:{x}",
            ),
            (
                Mode::Enforce,
                "s",
                Some("v2"),
                b"u",
                "rl1:e:x64:x73:x7632:m3p1000000:{x75}",
            ),
            (
                Mode::Enforce,
                "s",
                Some(""),
                b"u",
                "rl1:e:x64:x73:x:m3p1000000:{x75}",
            ),
            (
                Mode::Enforce,
                "é",
                None,
                b"u",
                "rl1:e:x64:xc3a9:-:m3p1000000:{x75}",
            ),
            (
                Mode::Enforce,
                "s",
                None,
                b"{a}:-",
                "rl1:e:x64:x73:-:m3p1000000:{x7b617d3a2d}",
            ),
            (
                Mode::Enforce,
                "s",
                None,
                b"\0\xff",
                "rl1:e:x64:x73:-:m3p1000000:{x00ff}",
            ),
        ];
        for (mode, name, prefix, client, expected) in cases {
            assert_eq!(key(mode, name, prefix, &three_per_second, client), expected);
        }
    }

    #[test]
    fn equivalent_durations_produce_the_same_key() {
        assert_eq!(
            key(
                Mode::Enforce,
                "s",
                None,
                &rate(3, Duration::from_secs(1)),
                b"u"
            ),
            key(
                Mode::Enforce,
                "s",
                None,
                &rate(3, Duration::from_millis(1000)),
                b"u"
            ),
        );
    }

    #[test]
    fn only_the_client_key_chooses_the_slot() {
        let name = ScopedLimitName::new("s").unwrap();
        let other_name = ScopedLimitName::new("t").unwrap();
        let client = ClientKey::new("u").unwrap();
        let slot = |mode, name, prefix, rate: &RateConfig| {
            StoreKey::new(mode, name, prefix, rate, &client)
                .unwrap()
                .slot()
        };
        let one = rate(3, Duration::from_secs(1));
        let two = rate(7, Duration::from_secs(60));
        let expected = slot(Mode::Enforce, &name, None, &one);
        assert_eq!(slot(Mode::Observe, &name, None, &one), expected);
        assert_eq!(slot(Mode::Enforce, &other_name, None, &one), expected);
        assert_eq!(slot(Mode::Enforce, &name, Some("v2"), &one), expected);
        assert_eq!(slot(Mode::Enforce, &name, None, &two), expected);

        let other_client = ClientKey::new("v").unwrap();
        assert_ne!(
            StoreKey::new(Mode::Enforce, &name, None, &one, &other_client)
                .unwrap()
                .slot(),
            expected
        );
    }

    #[test]
    fn modes_are_distinct_budgets() {
        let three = rate(3, Duration::from_secs(1));
        assert_ne!(
            key(Mode::Enforce, "s", None, &three, b"u"),
            key(Mode::Observe, "s", None, &three, b"u"),
        );
    }

    #[test]
    fn cluster_slot_matches_redis() {
        // CRC-16/XMODEM check value, and `CLUSTER KEYSLOT foo` from the Redis documentation.
        assert_eq!(cluster_slot(b"123456789"), 0x31C3 % CLUSTER_SLOTS);
        assert_eq!(cluster_slot(b"foo"), 12182);
    }

    #[test]
    fn identity_parts_are_bounded() {
        assert_eq!(ScopedLimitName::new(""), Err(IdentityError::Name));
        assert!(ScopedLimitName::new("n".repeat(MAX_NAME_BYTES)).is_ok());
        assert_eq!(
            ScopedLimitName::new("n".repeat(MAX_NAME_BYTES + 1)),
            Err(IdentityError::Name)
        );

        assert!(ClientKey::new("").is_ok());
        assert!(ClientKey::new("k".repeat(MAX_CLIENT_KEY_BYTES)).is_ok());
        assert_eq!(
            ClientKey::new("k".repeat(MAX_CLIENT_KEY_BYTES + 1)),
            Err(IdentityError::ClientKey)
        );

        assert_eq!(Namespace::new(""), Err(IdentityError::Namespace));
        assert_eq!(
            Namespace::new("n".repeat(MAX_NAMESPACE_BYTES + 1)),
            Err(IdentityError::Namespace)
        );

        let name = ScopedLimitName::new("s").unwrap();
        let client = ClientKey::new("u").unwrap();
        let prefix = "p".repeat(MAX_KEY_PREFIX_BYTES + 1);
        assert_eq!(
            StoreKey::new(
                Mode::Enforce,
                &name,
                Some(&prefix),
                &rate(1, Duration::from_secs(1)),
                &client
            ),
            Err(IdentityError::KeyPrefix)
        );
    }

    #[test]
    fn debug_output_hides_client_keys() {
        let client = ClientKey::new("secret-account").unwrap();
        let name = ScopedLimitName::new("s").unwrap();
        let store_key = StoreKey::new(
            Mode::Enforce,
            &name,
            None,
            &rate(1, Duration::from_secs(1)),
            &client,
        )
        .unwrap();
        assert!(!format!("{client:?}{store_key:?}").contains("secret"));
        assert!(!format!("{store_key:?}").contains(&encode(b"secret-account")[1..]));
    }
}
