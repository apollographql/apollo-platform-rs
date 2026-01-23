//! Type-safe HTTP header value conversion.

use http::HeaderValue;

/// Trait for types that can be infallibly converted to an HTTP header value.
///
/// Only implemented for types where conversion is guaranteed to produce a valid
/// `HeaderValue` (e.g., integers, booleans). Types like `String` are intentionally
/// excluded since they may contain non-visible ASCII characters that are invalid
/// in header values.
pub trait ToHeaderValue {
    /// Convert this value into a `HeaderValue`.
    ///
    /// Returns `None` only for wrapper types where the inner value may not be
    /// available (e.g., a future nullable wrapper). For all current implementations,
    /// this always returns `Some`.
    fn to_header_value(&self) -> Option<HeaderValue>;
}

impl ToHeaderValue for HeaderValue {
    fn to_header_value(&self) -> Option<HeaderValue> {
        Some(self.clone())
    }
}

impl ToHeaderValue for bool {
    fn to_header_value(&self) -> Option<HeaderValue> {
        Some(HeaderValue::from_static(if *self {
            "true"
        } else {
            "false"
        }))
    }
}

macro_rules! impl_to_header_value_for_int {
    ($($ty:ty),*) => {
        $(
            impl ToHeaderValue for $ty {
                fn to_header_value(&self) -> Option<HeaderValue> {
                    Some(HeaderValue::from(*self))
                }
            }
        )*
    };
}

impl_to_header_value_for_int!(u16, u32, u64, i16, i32, i64);

#[cfg(feature = "tower")]
mod redacted {
    use super::{HeaderValue, ToHeaderValue};
    use apollo_redaction::Redacted;

    impl<T: ToHeaderValue, R> ToHeaderValue for Redacted<T, R> {
        fn to_header_value(&self) -> Option<HeaderValue> {
            self.unredact().to_header_value()
        }
    }
}
