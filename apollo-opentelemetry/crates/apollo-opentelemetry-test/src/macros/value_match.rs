//! Type-safe attribute value matching for assertions.

use std::fmt::Debug;

use opentelemetry::Value;
use opentelemetry::logs::AnyValue;
use opentelemetry_sdk::metrics::data::{GaugeDataPoint, HistogramDataPoint, SumDataPoint};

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

    /// Returns `true` if this matcher asserts the named attribute is absent
    /// from the data point, span, or log record. Default `false` — existing
    /// matchers all assert presence.
    fn requires_absent(&self) -> bool {
        false
    }
}

/// Asserts the named attribute is absent from the matched data point, span, or log record.
///
/// Pass through the assertion macros in place of a value:
///
/// ```
/// use apollo_opentelemetry_test::{TelemetryContext, assert_metric, Absent};
/// use opentelemetry::metrics::MeterProvider;
///
/// let ctx = TelemetryContext::new();
/// let counter = opentelemetry::global::meter_provider()
///     .meter("test")
///     .u64_counter("requests")
///     .build();
/// counter.add(1, &[]);
///
/// // Match by absence using the `!"key"` shorthand:
/// assert_metric!(ctx, "requests", !"server.port");
///
/// // Or by passing `Absent` explicitly (works in any assertion macro):
/// assert_metric!(ctx, "requests", "server.port" = Absent);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Absent;

impl AttributeMatcher for Absent {
    fn matches_value(&self, _: &Value) -> bool {
        false
    }

    fn matches_any_value(&self, _: &AnyValue) -> bool {
        false
    }

    fn expected_type(&self) -> &'static str {
        "absent"
    }

    fn requires_absent(&self) -> bool {
        true
    }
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

/// Match metric values, building on the attribute matching code.
#[derive(Clone, Copy)]
pub enum MatchMetricValue<'a> {
    Value(&'a dyn AttributeMatcher),
    Sum(&'a dyn AttributeMatcher),
    Count(&'a dyn AttributeMatcher),
}

/// Helper trait to support all of OTel's AggregatedMetrics types in `MatchMetricValue`.
pub(crate) trait AggregatedValue {
    fn to_value(&self) -> opentelemetry::Value;
}

impl AggregatedValue for i64 {
    fn to_value(&self) -> opentelemetry::Value {
        opentelemetry::Value::I64(*self)
    }
}
impl AggregatedValue for u64 {
    fn to_value(&self) -> opentelemetry::Value {
        opentelemetry::Value::I64((*self).try_into().expect("u64 in tests must fit in i64"))
    }
}
impl AggregatedValue for f64 {
    fn to_value(&self) -> opentelemetry::Value {
        opentelemetry::Value::F64(*self)
    }
}

impl MatchMetricValue<'_> {
    /// Assert a data point matches the expected value.
    pub(crate) fn match_sum<Actual>(&self, sum: &SumDataPoint<Actual>) -> Result<(), String>
    where
        Actual: AggregatedValue + Copy,
    {
        let Self::Value(expected) = self else {
            panic!("unexpected sum data point");
        };

        let actual = sum.value().to_value();
        if expected.matches_value(&actual) {
            Ok(())
        } else {
            Err(format!(
                "expected value {expected:?}, got {}",
                describe_value(&actual)
            ))
        }
    }

    /// Assert a data point matches the expected value.
    pub(crate) fn match_gauge<Actual>(&self, gauge: &GaugeDataPoint<Actual>) -> Result<(), String>
    where
        Actual: AggregatedValue + Copy,
    {
        let Self::Value(expected) = self else {
            panic!("unexpected gauge data point");
        };

        let actual = gauge.value().to_value();
        if expected.matches_value(&actual) {
            Ok(())
        } else {
            Err(format!(
                "expected value {expected:?}, got {}",
                describe_value(&actual)
            ))
        }
    }

    /// Assert a data point matches the expected value.
    pub(crate) fn match_histogram<Actual>(
        &self,
        histogram: &HistogramDataPoint<Actual>,
    ) -> Result<(), String>
    where
        Actual: AggregatedValue + Copy,
    {
        match self {
            Self::Sum(expected) => {
                let actual = histogram.sum().to_value();
                if expected.matches_value(&actual) {
                    Ok(())
                } else {
                    Err(format!(
                        "expected sum {expected:?}, got {}",
                        describe_value(&actual)
                    ))
                }
            }
            Self::Count(expected) => {
                let actual = opentelemetry::Value::from(
                    i64::try_from(histogram.count()).expect("count does not fit in i64??"),
                );
                if expected.matches_value(&actual) {
                    Ok(())
                } else {
                    Err(format!(
                        "expected count {expected:?}, got {}",
                        describe_value(&actual)
                    ))
                }
            }

            _ => panic!("unexpected histogram data point"),
        }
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
