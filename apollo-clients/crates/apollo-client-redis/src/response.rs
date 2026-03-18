use apollo_errors::Error;
use http::Extensions;
use miette::Diagnostic;

#[derive(Debug)]
enum Body {
    Value(redis::Value),
    Pipeline(Vec<redis::Value>),
}

/// A Redis response: either a single value or a list of values from a pipeline.
#[derive(Debug)]
pub struct RedisResponse {
    /// Arbitrary typed data attached to this response, available to tower middleware layers.
    pub extensions: Extensions,
    body: Body,
}

impl RedisResponse {
    pub(crate) fn value(v: redis::Value) -> Self {
        Self { extensions: Extensions::new(), body: Body::Value(v) }
    }

    pub(crate) fn pipeline(vs: Vec<redis::Value>) -> Self {
        Self { extensions: Extensions::new(), body: Body::Pipeline(vs) }
    }

    /// Unwrap the single value from a command response.
    ///
    /// Returns an error if this is a pipeline response.
    pub fn into_value(self) -> Result<redis::Value, ResponseError> {
        match self.body {
            Body::Value(v) => Ok(v),
            Body::Pipeline(_) => Err(ResponseError::TypeMismatch {
                expected: "single value".to_string(),
                actual: "pipeline".to_string(),
            }),
        }
    }

    /// Unwrap the values from a pipeline response.
    ///
    /// Returns an error if this is a single command response.
    pub fn into_values(self) -> Result<Vec<redis::Value>, ResponseError> {
        match self.body {
            Body::Pipeline(vs) => Ok(vs),
            Body::Value(_) => Err(ResponseError::TypeMismatch {
                expected: "pipeline".to_string(),
                actual: "single value".to_string(),
            }),
        }
    }
}

/// Errors that can occur when converting a [`RedisResponse`] into a typed value.
#[derive(Debug, Error, Diagnostic)]
pub enum ResponseError {
    /// The Redis value is not the expected type.
    #[error("expected {expected}, got {actual}")]
    #[diagnostic(code(redis::type_mismatch))]
    TypeMismatch {
        /// The type that was expected.
        #[extension]
        expected: String,
        /// The type that was actually received.
        #[extension]
        actual: String,
    },

    /// The Redis value contains bytes that are not valid UTF-8.
    #[error("response bytes are not valid UTF-8")]
    #[diagnostic(code(redis::encoding))]
    Encoding {
        /// The underlying UTF-8 decoding error.
        #[source]
        source: std::string::FromUtf8Error,
    },
}

impl ResponseError {
    fn type_mismatch(expected: &str, actual: &redis::Value) -> Self {
        Self::TypeMismatch {
            expected: expected.to_string(),
            actual: value_kind(actual).to_string(),
        }
    }
}

fn value_kind(v: &redis::Value) -> &'static str {
    match v {
        redis::Value::Nil => "nil",
        redis::Value::Int(_) => "integer",
        redis::Value::BulkString(_) => "bulk string",
        redis::Value::Array(_) => "array",
        redis::Value::SimpleString(_) => "simple string",
        redis::Value::Okay => "OK",
        redis::Value::Map(_) => "map",
        redis::Value::Attribute { .. } => "attribute",
        redis::Value::Set(_) => "set",
        redis::Value::Double(_) => "double",
        redis::Value::Boolean(_) => "boolean",
        redis::Value::VerbatimString { .. } => "verbatim string",
        redis::Value::BigNumber(_) => "big number",
        redis::Value::Push { .. } => "push",
        redis::Value::ServerError(_) => "server error",
    }
}

fn bulk_string_to_string(bytes: Vec<u8>) -> Result<String, ResponseError> {
    String::from_utf8(bytes).map_err(|source| ResponseError::Encoding { source })
}

// All TryFrom impls operate on the Value variant. Pipeline responses must be
// unwrapped via into_values() and converted element-by-element.

impl TryFrom<RedisResponse> for String {
    type Error = ResponseError;

    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::BulkString(b) => bulk_string_to_string(b),
            redis::Value::SimpleString(s) => Ok(s),
            redis::Value::VerbatimString { text, .. } => Ok(text),
            other => Err(ResponseError::type_mismatch("string", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for Option<String> {
    type Error = ResponseError;

    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::Nil => Ok(None),
            redis::Value::BulkString(b) => bulk_string_to_string(b).map(Some),
            redis::Value::SimpleString(s) => Ok(Some(s)),
            redis::Value::VerbatimString { text, .. } => Ok(Some(text)),
            other => Err(ResponseError::type_mismatch("string or nil", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for i64 {
    type Error = ResponseError;

    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::Int(n) => Ok(n),
            other => Err(ResponseError::type_mismatch("integer", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for Option<i64> {
    type Error = ResponseError;

    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::Nil => Ok(None),
            redis::Value::Int(n) => Ok(Some(n)),
            other => Err(ResponseError::type_mismatch("integer or nil", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for bool {
    type Error = ResponseError;

    /// Converts a Redis response to a boolean.
    ///
    /// Accepts `Boolean` values (RESP3) and integer `0`/`1` responses
    /// (used by commands like `EXISTS`, `EXPIRE`, `SETNX`).
    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::Boolean(b) => Ok(b),
            redis::Value::Int(0) => Ok(false),
            redis::Value::Int(1) => Ok(true),
            other => Err(ResponseError::type_mismatch(
                "boolean or 0/1 integer",
                &other,
            )),
        }
    }
}

impl TryFrom<RedisResponse> for f64 {
    type Error = ResponseError;

    /// Converts a Redis response to a float.
    ///
    /// Accepts `Double` values (RESP3) and bulk strings (RESP2, used by
    /// commands like `ZSCORE`).
    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::Double(f) => Ok(f),
            redis::Value::BulkString(b) => {
                let s = bulk_string_to_string(b)?;
                s.parse().map_err(|_| ResponseError::TypeMismatch {
                    expected: "float".to_string(),
                    actual: format!("non-numeric bulk string {s:?}"),
                })
            }
            other => Err(ResponseError::type_mismatch("float", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for Vec<u8> {
    type Error = ResponseError;

    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        match resp.into_value()? {
            redis::Value::BulkString(b) => Ok(b),
            other => Err(ResponseError::type_mismatch("bulk string", &other)),
        }
    }
}

impl TryFrom<RedisResponse> for Vec<String> {
    type Error = ResponseError;

    /// Converts a Redis array or set response into a `Vec<String>`.
    ///
    /// Useful for commands like `LRANGE`, `SMEMBERS`, and `KEYS`.
    fn try_from(resp: RedisResponse) -> Result<Self, Self::Error> {
        let items = match resp.into_value()? {
            redis::Value::Array(items) | redis::Value::Set(items) => items,
            other => return Err(ResponseError::type_mismatch("array or set", &other)),
        };
        items
            .into_iter()
            .map(|v| match v {
                redis::Value::BulkString(b) => bulk_string_to_string(b),
                redis::Value::SimpleString(s) => Ok(s),
                redis::Value::VerbatimString { text, .. } => Ok(text),
                other => Err(ResponseError::type_mismatch("string", &other)),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val(v: redis::Value) -> RedisResponse {
        RedisResponse::value(v)
    }

    #[test]
    fn string_from_bulk() {
        let s = String::try_from(val(redis::Value::BulkString(b"hello".to_vec()))).unwrap();
        assert_eq!(s, "hello");
    }

    #[test]
    fn string_from_simple() {
        let s = String::try_from(val(redis::Value::SimpleString("OK".into()))).unwrap();
        assert_eq!(s, "OK");
    }

    #[test]
    fn option_string_nil() {
        let v = Option::<String>::try_from(val(redis::Value::Nil)).unwrap();
        assert_eq!(v, None);
    }

    #[test]
    fn option_string_some() {
        let v =
            Option::<String>::try_from(val(redis::Value::BulkString(b"hi".to_vec()))).unwrap();
        assert_eq!(v, Some("hi".to_string()));
    }

    #[test]
    fn integer() {
        let n = i64::try_from(val(redis::Value::Int(42))).unwrap();
        assert_eq!(n, 42);
    }

    #[test]
    fn bool_from_int() {
        assert!(!bool::try_from(val(redis::Value::Int(0))).unwrap());
        assert!(bool::try_from(val(redis::Value::Int(1))).unwrap());
    }

    #[test]
    fn bool_wrong_int_is_error() {
        assert!(bool::try_from(val(redis::Value::Int(2))).is_err());
    }

    #[test]
    fn type_mismatch_error() {
        let err = String::try_from(val(redis::Value::Int(1))).unwrap_err();
        let ResponseError::TypeMismatch { expected, actual } = err else {
            panic!("expected TypeMismatch");
        };
        assert_eq!(expected, "string");
        assert_eq!(actual, "integer");
    }

    #[test]
    fn pipeline_rejected_by_tryinto() {
        let resp = RedisResponse::pipeline(vec![redis::Value::Int(1)]);
        let err = String::try_from(resp).unwrap_err();
        assert!(matches!(err, ResponseError::TypeMismatch { .. }));
    }

    #[test]
    fn into_value_on_pipeline_is_error() {
        let resp = RedisResponse::pipeline(vec![]);
        assert!(resp.into_value().is_err());
    }

    #[test]
    fn into_values_on_single_is_error() {
        let resp = RedisResponse::value(redis::Value::Nil);
        assert!(resp.into_values().is_err());
    }

    #[test]
    fn vec_string_from_array() {
        let arr = redis::Value::Array(vec![
            redis::Value::BulkString(b"a".to_vec()),
            redis::Value::BulkString(b"b".to_vec()),
        ]);
        let v = Vec::<String>::try_from(val(arr)).unwrap();
        assert_eq!(v, ["a", "b"]);
    }
}
