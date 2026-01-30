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
    fn test_string_matches_string_value() {
        let value = Value::String(StringValue::from("hello"));
        assert!("hello".matches_value(&value));
        assert!(!"world".matches_value(&value));
        assert!(!42i64.matches_value(&value));
    }

    #[test]
    fn test_string_matches_string_any_value() {
        let value = AnyValue::String(StringValue::from("hello"));
        assert!("hello".matches_any_value(&value));
        assert!(!"world".matches_any_value(&value));
    }

    #[test]
    fn test_i64_matches_i64_value() {
        let value = Value::I64(42);
        assert!(42i64.matches_value(&value));
        assert!(42i32.matches_value(&value));
        assert!(!43i64.matches_value(&value));
        assert!(!"42".matches_value(&value));
    }

    #[test]
    fn test_i64_matches_int_any_value() {
        let value = AnyValue::Int(42);
        assert!(42i64.matches_any_value(&value));
        assert!(42i32.matches_any_value(&value));
        assert!(!43i64.matches_any_value(&value));
    }

    #[test]
    fn test_f64_matches_f64_value() {
        let value = Value::F64(1.5);
        assert!(1.5f64.matches_value(&value));
        assert!(!3.15f64.matches_value(&value));
        assert!(!"1.5".matches_value(&value));
    }

    #[test]
    fn test_f64_matches_double_any_value() {
        let value = AnyValue::Double(1.5);
        assert!(1.5f64.matches_any_value(&value));
        assert!(!3.15f64.matches_any_value(&value));
    }

    #[test]
    fn test_bool_matches_bool_value() {
        let value = Value::Bool(true);
        assert!(true.matches_value(&value));
        assert!(!false.matches_value(&value));
        assert!(!"true".matches_value(&value));
    }

    #[test]
    fn test_bool_matches_bool_any_value() {
        let value = AnyValue::Boolean(true);
        assert!(true.matches_any_value(&value));
        assert!(!false.matches_any_value(&value));
    }

    #[test]
    fn test_type_mismatch_returns_false() {
        let string_value = Value::String(StringValue::from("42"));
        let int_value = Value::I64(42);

        // String "42" should not match integer 42
        assert!(!42i64.matches_value(&string_value));
        // Integer 42 should not match string "42"
        assert!(!"42".matches_value(&int_value));
    }

    #[test]
    fn test_owned_string_matches() {
        let value = Value::String(StringValue::from("test"));
        let owned = String::from("test");
        assert!(owned.matches_value(&value));

        let any_value = AnyValue::String(StringValue::from("test"));
        assert!(owned.matches_any_value(&any_value));
    }

    #[test]
    fn test_string_ref_matches() {
        let value = Value::String(StringValue::from("test"));
        let owned = String::from("test");
        let borrowed: &String = &owned;
        assert!(borrowed.matches_value(&value));

        let any_value = AnyValue::String(StringValue::from("test"));
        assert!(borrowed.matches_any_value(&any_value));
    }

    #[test]
    fn test_expected_type_str() {
        assert_eq!("hello".expected_type(), "String");
    }

    #[test]
    fn test_expected_type_owned_string() {
        let s = String::from("test");
        assert_eq!(s.expected_type(), "String");
    }

    #[test]
    fn test_expected_type_bool() {
        assert_eq!(true.expected_type(), "Bool");
    }

    #[test]
    fn test_expected_type_integers() {
        assert_eq!(42i64.expected_type(), "I64");
        assert_eq!(42i32.expected_type(), "I64");
        assert_eq!(42i16.expected_type(), "I64");
        assert_eq!(42i8.expected_type(), "I64");
        assert_eq!(42u32.expected_type(), "I64");
        assert_eq!(42u16.expected_type(), "I64");
        assert_eq!(42u8.expected_type(), "I64");
    }

    #[test]
    fn test_expected_type_floats() {
        assert_eq!(3.14f64.expected_type(), "F64");
        assert_eq!(3.14f32.expected_type(), "F64");
    }

    #[test]
    fn test_describe_value() {
        assert_eq!(describe_value(&Value::Bool(true)), "Bool(true)");
        assert_eq!(describe_value(&Value::I64(42)), "I64(42)");
        assert_eq!(describe_value(&Value::F64(3.14)), "F64(3.14)");
        assert_eq!(
            describe_value(&Value::String(StringValue::from("hello"))),
            "String(\"hello\")"
        );
    }

    #[test]
    fn test_describe_any_value() {
        assert_eq!(describe_any_value(&AnyValue::Int(42)), "Int(42)");
        assert_eq!(describe_any_value(&AnyValue::Double(3.14)), "Double(3.14)");
        assert_eq!(
            describe_any_value(&AnyValue::String(StringValue::from("hello"))),
            "String(\"hello\")"
        );
        assert_eq!(
            describe_any_value(&AnyValue::Boolean(false)),
            "Boolean(false)"
        );
        assert_eq!(
            describe_any_value(&AnyValue::Bytes(vec![1, 2, 3].into())),
            "Bytes(3 bytes)"
        );
        assert_eq!(
            describe_any_value(&AnyValue::ListAny(vec![AnyValue::Int(1)].into())),
            "List(1 items)"
        );
    }

    #[test]
    fn test_expect_string_body_success() {
        let value = AnyValue::String(StringValue::from("test message"));
        assert_eq!(expect_string_body(&value), "test message");
    }

    #[test]
    #[should_panic(expected = "expected log body to be a String, got Int(42)")]
    fn test_expect_string_body_panic_on_int() {
        let value = AnyValue::Int(42);
        let _ = expect_string_body(&value);
    }

    #[test]
    fn test_small_integers_match() {
        let value = Value::I64(10);
        assert!(10i16.matches_value(&value));
        assert!(10i8.matches_value(&value));
        assert!(10u16.matches_value(&value));
        assert!(10u8.matches_value(&value));

        let any_value = AnyValue::Int(10);
        assert!(10i16.matches_any_value(&any_value));
        assert!(10i8.matches_any_value(&any_value));
        assert!(10u16.matches_any_value(&any_value));
        assert!(10u8.matches_any_value(&any_value));
    }

    #[test]
    fn test_f32_matches() {
        let value = Value::F64(1.5);
        assert!(1.5f32.matches_value(&value));

        let any_value = AnyValue::Double(1.5);
        assert!(1.5f32.matches_any_value(&any_value));
    }
}
