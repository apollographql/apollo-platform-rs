//! Built-in key extractor functions.
//!
//! A key extractor is a `Fn(&Req) -> Vec<u8>` supplied to the cache layer at construction.
//! It converts each incoming request into the bytes that identify it in the cache.
//!
//! The extractors in this module derive the key from a serde `Serialize` impl, so every
//! `#[derive(Serialize)]` field of the request contributes to the key automatically. Adding
//! a new field to the request struct extends the cache key without further changes.
//!
//! Callers can supply a custom `Fn(&Req) -> Vec<u8>` instead. When you do, remember that
//! **the extractor's coverage of the request is the cache's correctness guarantee.** If
//! your custom extractor misses a field that affects the response, the cache will return
//! stale data. Every time a new field is added to the request struct, you must consider
//! if the extractor should be updated to include it.
//!
//! # Panics
//!
//! Both extractors panic if `serde_json` fails to serialize the request. Types with a
//! `#[derive(Serialize)]` impl cannot fail, only manual `Serialize` impls that return
//! errors can trigger this. Prefer types that serialize infallibly, or write a custom
//! extractor.

use serde::Serialize;
use sha3::{Digest, Sha3_256};

/// Serialize the request with `serde_json`, then hash the bytes with SHA3-256.
///
/// Returns the 32-byte digest hex-encoded as 64 ASCII characters.
pub fn serialize_sha3<T: Serialize>(request: &T) -> Vec<u8> {
    let bytes = serde_json::to_vec(request).expect("cache key: request serialization failed");
    let digest = Sha3_256::digest(&bytes);
    hex::encode(digest).into_bytes()
}

/// Serialize the request with `serde_json` and use the JSON bytes directly as the key.
///
/// Produces human-readable keys.
pub fn serialize_plain<T: Serialize>(request: &T) -> Vec<u8> {
    serde_json::to_vec(request).expect("cache key: request serialization failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Serialize)]
    struct Req {
        query: &'static str,
        operation: Option<&'static str>,
    }

    #[test]
    fn sha3_key_is_stable_for_identical_requests() {
        let a = serialize_sha3(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        let b = serialize_sha3(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        assert_eq!(a, b);
    }

    #[test]
    fn sha3_key_differs_when_any_field_changes() {
        let base = serialize_sha3(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        let different_query = serialize_sha3(&Req {
            query: "query { me { name } }",
            operation: None,
        });
        let different_operation = serialize_sha3(&Req {
            query: "query { me { id } }",
            operation: Some("Me"),
        });
        assert_ne!(base, different_query);
        assert_ne!(base, different_operation);
    }

    #[test]
    fn sha3_key_is_hex_of_fixed_length() {
        let key = serialize_sha3(&Req {
            query: "q",
            operation: None,
        });
        // SHA3-256 → 32 bytes → 64 hex chars.
        assert_eq!(key.len(), 64);
        assert!(key.iter().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn plain_key_is_the_json_bytes() {
        let key = serialize_plain(&Req {
            query: "q",
            operation: Some("Op"),
        });
        assert_eq!(key, br#"{"query":"q","operation":"Op"}"#);
    }

    #[test]
    fn plain_key_is_stable_for_identical_requests() {
        let a = serialize_plain(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        let b = serialize_plain(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        assert_eq!(a, b);
    }

    #[test]
    fn plain_key_differs_when_any_field_changes() {
        let base = serialize_plain(&Req {
            query: "query { me { id } }",
            operation: None,
        });
        let different_query = serialize_plain(&Req {
            query: "query { me { name } }",
            operation: None,
        });
        let different_operation = serialize_plain(&Req {
            query: "query { me { id } }",
            operation: Some("Me"),
        });
        assert_ne!(base, different_query);
        assert_ne!(base, different_operation);
    }

    // serde_json rejects non-string map keys at runtime, which triggers the panic path.
    // Using HashMap<Vec<u8>, ()> exercises this without requiring a custom Serialize impl.

    #[test]
    #[should_panic(expected = "cache key: request serialization failed")]
    fn sha3_panics_on_serialization_failure() {
        use std::collections::HashMap;
        let mut m: HashMap<Vec<u8>, ()> = HashMap::new();
        m.insert(b"key".to_vec(), ());
        serialize_sha3(&m);
    }

    #[test]
    #[should_panic(expected = "cache key: request serialization failed")]
    fn plain_panics_on_serialization_failure() {
        use std::collections::HashMap;
        let mut m: HashMap<Vec<u8>, ()> = HashMap::new();
        m.insert(b"key".to_vec(), ());
        serialize_plain(&m);
    }
}
