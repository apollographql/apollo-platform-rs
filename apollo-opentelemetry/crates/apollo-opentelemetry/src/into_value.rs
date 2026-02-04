//! Trait for converting values into OpenTelemetry attribute values.
//!
//! This trait allows custom types to be used as span/metric attributes without
//! requiring explicit `.to_string()` or other conversions at the call site.

use opentelemetry::Value;

/// Converts a value into an OpenTelemetry [`Value`] for use as an attribute.
///
/// This trait is used by the `#[traced]` macro to convert attribute values.
/// Implement this trait for `&YourType` and `&&YourType` to enable your type
/// as an attribute (the macro always takes references).
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry::{IntoValue, impl_into_value};
/// use opentelemetry::Value;
///
/// struct UserId(u64);
///
/// impl_into_value!(UserId => Value::I64(self.0 as i64));
/// ```
pub trait IntoValue {
    /// Converts this value into an OpenTelemetry [`Value`].
    fn into_value(self) -> Value;
}

/// Implements `IntoValue` for `&T` and `&&T` with a custom expression.
///
/// The expression has access to `self` which is `&T`.
///
/// # Examples
///
/// ```ignore
/// // For a type that converts to i64
/// impl_into_value!(MyId => Value::I64(self.0 as i64));
///
/// // For a type that converts to String
/// impl_into_value!(MyType => Value::String(self.to_string().into()));
/// ```
#[macro_export]
macro_rules! impl_into_value {
    ($ty:ty => $expr:expr) => {
        impl $crate::IntoValue for &$ty {
            fn into_value(self) -> $crate::__private::opentelemetry::Value {
                $expr
            }
        }

        impl $crate::IntoValue for &&$ty {
            fn into_value(self) -> $crate::__private::opentelemetry::Value {
                // Dereference once to get &T, then use the same expression
                let self_ = *self;
                let self_ref: &$ty = self_;
                // Rebind self for the expression
                {
                    #[allow(unused_variables)]
                    let self_val = self_ref;
                    // Can't easily rebind self, so we'll just call the &T impl
                    <&$ty as $crate::IntoValue>::into_value(self_ref)
                }
            }
        }
    };
}

// Internal macro for implementing IntoValue for primitive Copy types
macro_rules! impl_into_value_copy {
    ($ty:ty => $variant:ident) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Value {
                Value::$variant(*self)
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Value {
                Value::$variant(**self)
            }
        }
    };
    // With cast
    ($ty:ty => $variant:ident as $cast:ty) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Value {
                Value::$variant(*self as $cast)
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Value {
                Value::$variant(**self as $cast)
            }
        }
    };
}

// Internal macro for implementing IntoValue for string-like types
macro_rules! impl_into_value_string {
    ($ty:ty) => {
        impl IntoValue for &$ty {
            fn into_value(self) -> Value {
                Value::String(self.to_string().into())
            }
        }

        impl IntoValue for &&$ty {
            fn into_value(self) -> Value {
                Value::String((*self).to_string().into())
            }
        }
    };
}

// ============ Primitive implementations ============

// Strings
impl_into_value_string!(str);
impl_into_value_string!(String);

// Integers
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

// Floats
impl_into_value_copy!(f64 => F64);
impl_into_value_copy!(f32 => F64 as f64);

// Bool
impl_into_value_copy!(bool => Bool);

// ============ Pass-through for Value ============

impl IntoValue for &Value {
    fn into_value(self) -> Value {
        self.clone()
    }
}

impl IntoValue for &&Value {
    fn into_value(self) -> Value {
        (*self).clone()
    }
}

// ============ HTTP types (behind feature flag) ============

#[cfg(feature = "http")]
mod http_impl {
    use super::{IntoValue, Value};

    impl IntoValue for &http::Method {
        fn into_value(self) -> Value {
            Value::String(self.to_string().into())
        }
    }

    impl IntoValue for &&http::Method {
        fn into_value(self) -> Value {
            Value::String((*self).to_string().into())
        }
    }

    impl IntoValue for &http::StatusCode {
        fn into_value(self) -> Value {
            Value::I64(self.as_u16() as i64)
        }
    }

    impl IntoValue for &&http::StatusCode {
        fn into_value(self) -> Value {
            Value::I64((*self).as_u16() as i64)
        }
    }

    impl IntoValue for &http::Version {
        fn into_value(self) -> Value {
            Value::String(format!("{self:?}").into())
        }
    }

    impl IntoValue for &&http::Version {
        fn into_value(self) -> Value {
            Value::String(format!("{:?}", *self).into())
        }
    }
}
