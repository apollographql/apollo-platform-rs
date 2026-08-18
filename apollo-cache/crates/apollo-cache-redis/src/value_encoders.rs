//! Built-in value encoder and decoder functions.
//!
//! A value encoder is a `Fn(&Res) -> Vec<u8>` and a value decoder is a
//! `Fn(&[u8]) -> Result<Res, Box<dyn std::error::Error + Send + Sync>>`, both supplied
//! to the cache layer at construction. The layer stores and retrieves raw bytes; the
//! encoder and decoder determine the wire format.
//!
//! The functions in this module use `serde_json` as the wire format. Supply a custom pair
//! for types that use a different serialization format (e.g. protobuf).
//!
//! # Panics
//!
//! [`json_encode`] panics if `serde_json` fails to serialize the value. Types with a
//! `#[derive(Serialize)]` impl cannot fail; only manual `Serialize` impls that explicitly
//! return errors can trigger this.

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Serialize `value` to JSON bytes.
///
/// # Panics
///
/// Panics if the type's `Serialize` implementation returns an error.
pub fn json_encode<Res: Serialize>(value: &Res) -> Vec<u8> {
    serde_json::to_vec(value).expect("cache value: response serialization failed")
}

/// Deserialize `bytes` from JSON into `Res`.
///
/// Returns `Err` if the bytes are not valid JSON or do not match `Res`. The layer
/// treats a decode error as a cache miss.
pub fn json_decode<Res: DeserializeOwned>(
    bytes: &[u8],
) -> Result<Res, Box<dyn std::error::Error + Send + Sync>> {
    serde_json::from_slice(bytes).map_err(|e| Box::new(e) as _)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Response {
        value: String,
    }

    #[test]
    fn roundtrip() {
        let original = Response {
            value: "hello".to_string(),
        };
        let bytes = json_encode(&original);
        let decoded: Response = json_decode(&bytes).unwrap();
        assert_eq!(decoded, original);
    }

    #[test]
    fn decode_returns_err_on_bad_bytes() {
        // Not JSON at all.
        assert!(json_decode::<Response>(b"not json").is_err());
        // Valid JSON but wrong shape.
        assert!(json_decode::<Response>(b"42").is_err());
    }

    #[test]
    #[should_panic(expected = "cache value: response serialization failed")]
    fn encode_panics_on_serialization_failure() {
        use std::collections::HashMap;
        // serde_json rejects non-string map keys at runtime — this triggers the panic.
        let mut m: HashMap<Vec<u8>, ()> = HashMap::new();
        m.insert(b"key".to_vec(), ());
        json_encode(&m);
    }
}
