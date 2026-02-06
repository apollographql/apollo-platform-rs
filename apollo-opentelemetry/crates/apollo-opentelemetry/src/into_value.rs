//! Trait for converting values into OpenTelemetry attribute values.
//!
//! This module provides the [`IntoValue`] trait which allows types to be converted
//! into OpenTelemetry [`Value`]s for use as span or event attributes.
//!
//! The trait returns `Option<Value>` to support optional attributes - if `None` is
//! returned, the attribute is skipped rather than set to a null value.

use opentelemetry::Value;

/// Converts a value into an OpenTelemetry [`Value`] for use as an attribute.
///
/// Returns `Option<Value>` to support optional attributes. When the result is
/// `None`, the attribute should be skipped entirely.
///
/// This trait is implemented for references (`&T` and `&&T`) rather than owned
/// values, allowing attribute values to be borrowed without moving.
///
/// # Implementing for Custom Types
///
/// Use the [`impl_into_value!`](crate::impl_into_value!) macro to implement this trait for your types:
///
/// ```ignore
/// use apollo_opentelemetry::impl_into_value;
/// use opentelemetry::Value;
///
/// struct UserId(u64);
///
/// impl_into_value!(UserId => Value::I64(self.0 as i64));
/// ```
pub trait IntoValue {
    /// Converts this value into an OpenTelemetry [`Value`].
    ///
    /// Returns `None` if the attribute should be skipped.
    fn into_value(self) -> Option<Value>;
}

// ============ Option implementations ============

impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Option<Value> {
        self.and_then(|val| val.into_value())
    }
}

impl<T> IntoValue for &Option<T>
where
    for<'a> &'a T: IntoValue,
{
    fn into_value(self) -> Option<Value> {
        self.as_ref().and_then(|val| val.into_value())
    }
}

impl<T> IntoValue for &&Option<T>
where
    for<'a> &'a T: IntoValue,
{
    fn into_value(self) -> Option<Value> {
        self.as_ref().and_then(|val| val.into_value())
    }
}

// ============ Public macro for custom types ============

/// Implements [`IntoValue`] for `&T` and `&&T` with a custom expression.
///
/// The expression has access to `self` which is `&T`.
///
/// # Examples
///
/// ```ignore
/// use apollo_opentelemetry::impl_into_value;
/// use opentelemetry::Value;
///
/// struct UserId(u64);
/// impl_into_value!(UserId => Value::I64(self.0 as i64));
///
/// struct RequestId(String);
/// impl_into_value!(RequestId => Value::String(self.0.clone().into()));
/// ```
#[macro_export]
macro_rules! impl_into_value {
    ($ty:ty => $expr:expr) => {
        impl $crate::IntoValue for &$ty {
            fn into_value(self) -> Option<$crate::__private::opentelemetry::Value> {
                Some($expr)
            }
        }

        impl $crate::IntoValue for &&$ty {
            fn into_value(self) -> Option<$crate::__private::opentelemetry::Value> {
                <&$ty as $crate::IntoValue>::into_value(*self)
            }
        }
    };
}

// ============ Internal macros for primitive implementations ============

macro_rules! impl_into_value_copy {
    ($ty:ty => $variant:ident) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::$variant(*self))
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::$variant(**self))
            }
        }
    };
    ($ty:ty => $variant:ident as $cast:ty) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::$variant(*self as $cast))
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::$variant(**self as $cast))
            }
        }
    };
}

macro_rules! impl_into_value_string {
    ($ty:ty) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::String(self.to_string().into()))
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Option<Value> {
                Some(Value::String((*self).to_string().into()))
            }
        }
    };
}

// ============ Primitive implementations ============

impl_into_value_string!(str);
impl_into_value_string!(String);

impl_into_value_copy!(i64 => I64);
impl_into_value_copy!(i32 => I64 as i64);
impl_into_value_copy!(i16 => I64 as i64);
impl_into_value_copy!(i8 => I64 as i64);
impl_into_value_copy!(u64 => I64 as i64);
impl_into_value_copy!(u32 => I64 as i64);
impl_into_value_copy!(u16 => I64 as i64);
impl_into_value_copy!(u8 => I64 as i64);
impl_into_value_copy!(usize => I64 as i64);
impl_into_value_copy!(isize => I64 as i64);

impl_into_value_copy!(f64 => F64);
impl_into_value_copy!(f32 => F64 as f64);

impl_into_value_copy!(bool => Bool);

// ============ Value pass-through ============

impl IntoValue for &Value {
    fn into_value(self) -> Option<Value> {
        Some(self.clone())
    }
}

impl IntoValue for &&Value {
    fn into_value(self) -> Option<Value> {
        Some((*self).clone())
    }
}

// ============ HTTP type implementations ============

#[cfg(feature = "http")]
mod http_impl {
    use super::{IntoValue, Value};

    impl IntoValue for &http::Method {
        fn into_value(self) -> Option<Value> {
            Some(Value::String(self.to_string().into()))
        }
    }

    impl IntoValue for &&http::Method {
        fn into_value(self) -> Option<Value> {
            Some(Value::String((*self).to_string().into()))
        }
    }

    impl IntoValue for &http::StatusCode {
        fn into_value(self) -> Option<Value> {
            Some(Value::I64(self.as_u16() as i64))
        }
    }

    impl IntoValue for &&http::StatusCode {
        fn into_value(self) -> Option<Value> {
            Some(Value::I64((*self).as_u16() as i64))
        }
    }

    impl IntoValue for &http::Version {
        fn into_value(self) -> Option<Value> {
            Some(Value::String(format!("{self:?}").into()))
        }
    }

    impl IntoValue for &&http::Version {
        fn into_value(self) -> Option<Value> {
            Some(Value::String(format!("{:?}", *self).into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_string_types() {
        let hello: &str = "hello";
        assert_eq!(
            IntoValue::into_value(hello),
            Some(Value::String("hello".into()))
        );
        assert_eq!(
            IntoValue::into_value(&String::from("world")),
            Some(Value::String("world".into()))
        );
    }

    #[test]
    fn test_integer_types() {
        assert_eq!(IntoValue::into_value(&42i64), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42i32), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42i16), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42i8), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42u64), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42u32), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42u16), Some(Value::I64(42)));
        assert_eq!(IntoValue::into_value(&42u8), Some(Value::I64(42)));
    }

    #[test]
    fn test_float_types() {
        assert_eq!(IntoValue::into_value(&2.5f64), Some(Value::F64(2.5)));
        assert_eq!(
            IntoValue::into_value(&2.5f32),
            Some(Value::F64(2.5f32 as f64))
        );
    }

    #[test]
    fn test_bool() {
        assert_eq!(IntoValue::into_value(&true), Some(Value::Bool(true)));
        assert_eq!(IntoValue::into_value(&false), Some(Value::Bool(false)));
    }

    #[test]
    fn test_option_some() {
        let value: Option<i64> = Some(42);
        assert_eq!(IntoValue::into_value(&value), Some(Value::I64(42)));
    }

    #[test]
    fn test_option_none() {
        let value: Option<i64> = None;
        assert_eq!(IntoValue::into_value(&value), None);
    }

    #[test]
    fn test_option_some_string() {
        let value: Option<String> = Some("hello".to_string());
        assert_eq!(
            IntoValue::into_value(&value),
            Some(Value::String("hello".into()))
        );
    }

    #[test]
    fn test_double_reference() {
        let value = 42i64;
        let ref1 = &value;
        let ref2 = &ref1;
        assert_eq!(IntoValue::into_value(ref2), Some(Value::I64(42)));
    }

    #[test]
    fn test_value_passthrough() {
        let value = Value::String("test".into());
        assert_eq!(
            IntoValue::into_value(&value),
            Some(Value::String("test".into()))
        );
    }
}

// ============ Tonic/gRPC type implementations ============

#[cfg(feature = "grpc")]
mod tonic_impl {
    use super::{IntoValue, Value};

    impl IntoValue for &tonic::Code {
        fn into_value(self) -> Option<Value> {
            // Use the canonical gRPC status code name
            let name = match *self {
                tonic::Code::Ok => "OK",
                tonic::Code::Cancelled => "CANCELLED",
                tonic::Code::Unknown => "UNKNOWN",
                tonic::Code::InvalidArgument => "INVALID_ARGUMENT",
                tonic::Code::DeadlineExceeded => "DEADLINE_EXCEEDED",
                tonic::Code::NotFound => "NOT_FOUND",
                tonic::Code::AlreadyExists => "ALREADY_EXISTS",
                tonic::Code::PermissionDenied => "PERMISSION_DENIED",
                tonic::Code::ResourceExhausted => "RESOURCE_EXHAUSTED",
                tonic::Code::FailedPrecondition => "FAILED_PRECONDITION",
                tonic::Code::Aborted => "ABORTED",
                tonic::Code::OutOfRange => "OUT_OF_RANGE",
                tonic::Code::Unimplemented => "UNIMPLEMENTED",
                tonic::Code::Internal => "INTERNAL",
                tonic::Code::Unavailable => "UNAVAILABLE",
                tonic::Code::DataLoss => "DATA_LOSS",
                tonic::Code::Unauthenticated => "UNAUTHENTICATED",
            };
            Some(Value::String(name.into()))
        }
    }

    impl IntoValue for &&tonic::Code {
        fn into_value(self) -> Option<Value> {
            <&tonic::Code as IntoValue>::into_value(*self)
        }
    }

    impl IntoValue for &tonic::Status {
        fn into_value(self) -> Option<Value> {
            // Convert status to its code name
            IntoValue::into_value(&self.code())
        }
    }

    impl IntoValue for &&tonic::Status {
        fn into_value(self) -> Option<Value> {
            <&tonic::Status as IntoValue>::into_value(*self)
        }
    }

    // MetadataKey for ASCII metadata
    impl IntoValue for &tonic::metadata::MetadataKey<tonic::metadata::Ascii> {
        fn into_value(self) -> Option<Value> {
            Some(Value::String(self.as_str().to_string().into()))
        }
    }

    impl IntoValue for &&tonic::metadata::MetadataKey<tonic::metadata::Ascii> {
        fn into_value(self) -> Option<Value> {
            <&tonic::metadata::MetadataKey<tonic::metadata::Ascii> as IntoValue>::into_value(*self)
        }
    }

    // MetadataKey for binary metadata
    impl IntoValue for &tonic::metadata::MetadataKey<tonic::metadata::Binary> {
        fn into_value(self) -> Option<Value> {
            Some(Value::String(self.as_str().to_string().into()))
        }
    }

    impl IntoValue for &&tonic::metadata::MetadataKey<tonic::metadata::Binary> {
        fn into_value(self) -> Option<Value> {
            <&tonic::metadata::MetadataKey<tonic::metadata::Binary> as IntoValue>::into_value(*self)
        }
    }

    // MetadataValue for ASCII - convert to owned string
    impl IntoValue for &tonic::metadata::MetadataValue<tonic::metadata::Ascii> {
        fn into_value(self) -> Option<Value> {
            self.to_str()
                .ok()
                .map(|s| Value::String(s.to_string().into()))
        }
    }

    impl IntoValue for &&tonic::metadata::MetadataValue<tonic::metadata::Ascii> {
        fn into_value(self) -> Option<Value> {
            <&tonic::metadata::MetadataValue<tonic::metadata::Ascii> as IntoValue>::into_value(
                *self,
            )
        }
    }

    // Binary metadata values are converted to base64
    impl IntoValue for &tonic::metadata::MetadataValue<tonic::metadata::Binary> {
        fn into_value(self) -> Option<Value> {
            use base64::Engine;
            let bytes = self.as_encoded_bytes();
            let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
            Some(Value::String(encoded.into()))
        }
    }

    impl IntoValue for &&tonic::metadata::MetadataValue<tonic::metadata::Binary> {
        fn into_value(self) -> Option<Value> {
            <&tonic::metadata::MetadataValue<tonic::metadata::Binary> as IntoValue>::into_value(
                *self,
            )
        }
    }
}

#[cfg(all(test, feature = "http"))]
mod http_tests {
    use super::*;

    #[test]
    fn test_http_method() {
        assert_eq!(
            IntoValue::into_value(&http::Method::GET),
            Some(Value::String("GET".into()))
        );
        assert_eq!(
            IntoValue::into_value(&http::Method::POST),
            Some(Value::String("POST".into()))
        );
    }

    #[test]
    fn test_http_status_code() {
        assert_eq!(
            IntoValue::into_value(&http::StatusCode::OK),
            Some(Value::I64(200))
        );
        assert_eq!(
            IntoValue::into_value(&http::StatusCode::NOT_FOUND),
            Some(Value::I64(404))
        );
    }

    #[test]
    fn test_http_version() {
        assert_eq!(
            IntoValue::into_value(&http::Version::HTTP_11),
            Some(Value::String("HTTP/1.1".into()))
        );
        assert_eq!(
            IntoValue::into_value(&http::Version::HTTP_2),
            Some(Value::String("HTTP/2.0".into()))
        );
    }

    #[test]
    fn test_http_option() {
        let method: Option<http::Method> = Some(http::Method::GET);
        assert_eq!(
            IntoValue::into_value(&method),
            Some(Value::String("GET".into()))
        );

        let no_method: Option<http::Method> = None;
        assert_eq!(IntoValue::into_value(&no_method), None);
    }
}

#[cfg(all(test, feature = "grpc"))]
mod tonic_tests {
    use super::*;

    #[test]
    fn test_tonic_code() {
        assert_eq!(
            IntoValue::into_value(&tonic::Code::Ok),
            Some(Value::String("OK".into()))
        );
        assert_eq!(
            IntoValue::into_value(&tonic::Code::InvalidArgument),
            Some(Value::String("INVALID_ARGUMENT".into()))
        );
        assert_eq!(
            IntoValue::into_value(&tonic::Code::NotFound),
            Some(Value::String("NOT_FOUND".into()))
        );
    }

    #[test]
    fn test_tonic_status() {
        let status = tonic::Status::not_found("resource missing");
        assert_eq!(
            IntoValue::into_value(&status),
            Some(Value::String("NOT_FOUND".into()))
        );
    }

    #[test]
    fn test_tonic_metadata_key() {
        let key: tonic::metadata::MetadataKey<tonic::metadata::Ascii> =
            "x-request-id".parse().unwrap();
        assert_eq!(
            IntoValue::into_value(&key),
            Some(Value::String("x-request-id".into()))
        );
    }

    #[test]
    fn test_tonic_metadata_value_ascii() {
        let value: tonic::metadata::MetadataValue<tonic::metadata::Ascii> =
            "test-value".parse().unwrap();
        assert_eq!(
            IntoValue::into_value(&value),
            Some(Value::String("test-value".into()))
        );
    }

    #[test]
    fn test_tonic_code_option() {
        let code: Option<tonic::Code> = Some(tonic::Code::Ok);
        assert_eq!(
            IntoValue::into_value(&code),
            Some(Value::String("OK".into()))
        );

        let no_code: Option<tonic::Code> = None;
        assert_eq!(IntoValue::into_value(&no_code), None);
    }
}
