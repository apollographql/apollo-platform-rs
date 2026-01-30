//! Type-safe attribute value matching for assertions.

use std::fmt::Debug;

use opentelemetry::Value;
use opentelemetry::logs::AnyValue;

/// Trait for matching Rust values against OpenTelemetry attribute values.
///
/// This enables type-safe comparisons in assertion macros - a string value
/// will only match a string attribute, an integer only matches an integer, etc.
pub trait AttributeMatcher: Debug {
    /// Check if this value matches an OpenTelemetry `Value` (used in spans/metrics).
    fn matches_value(&self, actual: &Value) -> bool;

    /// Check if this value matches an OpenTelemetry `AnyValue` (used in logs).
    fn matches_any_value(&self, actual: &AnyValue) -> bool;

    /// Returns a description of the expected type for error messages.
    fn expected_type(&self) -> &'static str;
}

/// Returns a human-readable description of a `Value`'s type and content.
pub fn describe_value(value: &Value) -> String {
    match value {
        Value::Bool(b) => format!("Bool({})", b),
        Value::I64(i) => format!("I64({})", i),
        Value::F64(f) => format!("F64({})", f),
        Value::String(s) => format!("String({:?})", s.as_str()),
        Value::Array(arr) => format!("Array({:?})", arr),
        _ => "Unknown".to_string(),
    }
}

/// Returns a human-readable description of an `AnyValue`'s type and content.
pub fn describe_any_value(value: &AnyValue) -> String {
    match value {
        AnyValue::Int(i) => format!("Int({})", i),
        AnyValue::Double(d) => format!("Double({})", d),
        AnyValue::String(s) => format!("String({:?})", s.as_str()),
        AnyValue::Boolean(b) => format!("Boolean({})", b),
        AnyValue::Bytes(bytes) => format!("Bytes({} bytes)", bytes.len()),
        AnyValue::ListAny(list) => format!("List({} items)", list.len()),
        AnyValue::Map(map) => format!("Map({} entries)", map.len()),
        _ => "Unknown".to_string(),
    }
}

/// Extracts a string from an `AnyValue`, panicking if it's not a string.
///
/// Log bodies from the `log` crate are always strings. This function enforces
/// that expectation and provides a clear error if the body is unexpectedly
/// a different type.
pub fn expect_string_body(value: &AnyValue) -> &str {
    match value {
        AnyValue::String(s) => s.as_str(),
        other => panic!(
            "expected log body to be a String, got {}",
            describe_any_value(other)
        ),
    }
}

// String types

impl AttributeMatcher for &str {
    fn matches_value(&self, actual: &Value) -> bool {
        matches!(actual, Value::String(s) if s.as_str() == *self)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        matches!(actual, AnyValue::String(s) if s.as_str() == *self)
    }

    fn expected_type(&self) -> &'static str {
        "String"
    }
}

impl AttributeMatcher for String {
    fn matches_value(&self, actual: &Value) -> bool {
        self.as_str().matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        self.as_str().matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "String"
    }
}

impl AttributeMatcher for &String {
    fn matches_value(&self, actual: &Value) -> bool {
        self.as_str().matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        self.as_str().matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "String"
    }
}

// Boolean

impl AttributeMatcher for bool {
    fn matches_value(&self, actual: &Value) -> bool {
        matches!(actual, Value::Bool(v) if *v == *self)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        matches!(actual, AnyValue::Boolean(v) if *v == *self)
    }

    fn expected_type(&self) -> &'static str {
        "Bool"
    }
}

// Signed integers (OTel uses i64)

impl AttributeMatcher for i64 {
    fn matches_value(&self, actual: &Value) -> bool {
        matches!(actual, Value::I64(v) if *v == *self)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        matches!(actual, AnyValue::Int(v) if *v == *self)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

impl AttributeMatcher for i32 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

impl AttributeMatcher for i16 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

impl AttributeMatcher for i8 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

// Unsigned integers (converted to i64, will fail for values > i64::MAX)

impl AttributeMatcher for u32 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

impl AttributeMatcher for u16 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

impl AttributeMatcher for u8 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as i64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as i64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "I64"
    }
}

// Floating point (OTel uses f64)

impl AttributeMatcher for f64 {
    fn matches_value(&self, actual: &Value) -> bool {
        match actual {
            Value::F64(v) => (*v - *self).abs() < f64::EPSILON,
            _ => false,
        }
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        match actual {
            AnyValue::Double(v) => (*v - *self).abs() < f64::EPSILON,
            _ => false,
        }
    }

    fn expected_type(&self) -> &'static str {
        "F64"
    }
}

impl AttributeMatcher for f32 {
    fn matches_value(&self, actual: &Value) -> bool {
        (*self as f64).matches_value(actual)
    }

    fn matches_any_value(&self, actual: &AnyValue) -> bool {
        (*self as f64).matches_any_value(actual)
    }

    fn expected_type(&self) -> &'static str {
        "F64"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentelemetry::StringValue;

    #[test]
    fn test_attribute_matcher() {
        // String matching
        let str_val = Value::String(StringValue::from("hello"));
        assert!("hello".matches_value(&str_val));
        assert!(String::from("hello").matches_value(&str_val));
        assert!(!"world".matches_value(&str_val));

        // Integer matching (various sizes convert to i64)
        let int_val = Value::I64(42);
        assert!(42i64.matches_value(&int_val));
        assert!(42i32.matches_value(&int_val));
        assert!(42u8.matches_value(&int_val));

        // Float matching
        let float_val = Value::F64(1.5);
        assert!(1.5f64.matches_value(&float_val));
        assert!(1.5f32.matches_value(&float_val));

        // Bool matching
        let bool_val = Value::Bool(true);
        assert!(true.matches_value(&bool_val));
        assert!(!false.matches_value(&bool_val));

        // Type mismatches return false
        assert!(!42i64.matches_value(&str_val));
        assert!(!"42".matches_value(&int_val));
    }

    #[test]
    fn test_attribute_matcher_any_value() {
        // AnyValue is used for logs
        assert!("test".matches_any_value(&AnyValue::String("test".into())));
        assert!(42i64.matches_any_value(&AnyValue::Int(42)));
        assert!(1.5f64.matches_any_value(&AnyValue::Double(1.5)));
        assert!(true.matches_any_value(&AnyValue::Boolean(true)));
    }

    #[test]
    fn test_describe_value() {
        assert_eq!(describe_value(&Value::Bool(true)), "Bool(true)");
        assert_eq!(describe_value(&Value::I64(42)), "I64(42)");
        assert_eq!(describe_value(&Value::F64(2.5)), "F64(2.5)");
    }

    #[test]
    fn test_expect_string_body() {
        let value = AnyValue::String(StringValue::from("message"));
        assert_eq!(expect_string_body(&value), "message");
    }

    #[test]
    #[should_panic(expected = "expected log body to be a String")]
    fn test_expect_string_body_panics_on_non_string() {
        expect_string_body(&AnyValue::Int(42));
    }
}
