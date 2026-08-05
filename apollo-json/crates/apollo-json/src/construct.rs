//! Building standalone values from Rust data.

use bytes::Bytes;

use crate::arena::Arena;
use crate::builder::{DocumentBuilder, NewValue};
use crate::document::{Document, Value};
use crate::node::Node;

impl Value {
    /// A `null` value.
    pub fn null() -> Value {
        scalar(|_| Node::Null)
    }

    /// An array holding `items`, in order.
    ///
    /// A [`Value`] item is adopted by reference, so the array pins the arena
    /// that item came from; [`Value::detach`] severs that before retention.
    /// Non-finite floats land as `null`.
    ///
    /// # Example
    /// ```
    /// use apollo_json::Value;
    ///
    /// assert_eq!(Value::array(["a", "b"]).to_string(), r#"["a","b"]"#);
    /// assert_eq!(Value::array(Vec::<Value>::new()).to_string(), "[]");
    /// ```
    pub fn array<I>(items: I) -> Value
    where
        I: IntoIterator,
        I::Item: Into<NewValue>,
    {
        let mut builder = DocumentBuilder::new_array();
        for item in items {
            builder
                .push(json_scalar(item.into()))
                .expect("an array root accepts elements, and no float reaches it non-finite");
        }
        builder.seal().root_handle()
    }

    /// An object holding `entries`, in iteration order. A repeated key keeps
    /// its first position and its last value, matching what parsing
    /// `{"a":1,"a":2}` produces.
    ///
    /// A [`Value`] entry is adopted by reference, so the object pins the arena
    /// that value came from; [`Value::detach`] severs that before retention.
    /// Non-finite floats land as `null`.
    ///
    /// # Example
    /// ```
    /// use apollo_json::Value;
    ///
    /// let object = Value::object([("id", 7i64)]);
    /// assert_eq!(object.to_string(), r#"{"id":7}"#);
    /// ```
    pub fn object<I, K, V>(entries: I) -> Value
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<str>,
        V: Into<NewValue>,
    {
        let mut builder = DocumentBuilder::new();
        for (key, value) in entries {
            builder
                .set(key.as_ref(), json_scalar(value.into()))
                .expect("an object root accepts any key, and no float reaches it non-finite");
        }
        builder.seal().root_handle()
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Value {
        scalar(|arena| Node::OwnedString(arena.alloc_text(value.as_bytes())))
    }
}

impl From<String> for Value {
    fn from(value: String) -> Value {
        Value::from(value.as_str())
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Value {
        scalar(|_| Node::Bool(value))
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Value {
        number(&value.to_string())
    }
}

impl From<u64> for Value {
    /// Keeps every digit of values above [`i64::MAX`] — numbers are stored as
    /// their literal text.
    fn from(value: u64) -> Value {
        number(&value.to_string())
    }
}

impl From<f64> for Value {
    /// Formats the float the way `serde_json` does. Infinity and NaN have no
    /// JSON form and become `null`, again as `serde_json` writes them.
    fn from(value: f64) -> Value {
        match serde_json::Number::from_f64(value) {
            Some(number_value) => number(&number_value.to_string()),
            None => Value::null(),
        }
    }
}

/// Widens the smaller integer types into the `i64` and `u64` impls above, so
/// callers holding a `usize` count or a `u32` id do not have to cast at every
/// call site.
macro_rules! from_integer {
    ($($signed:ty),* ; $($unsigned:ty),*) => {
        $(
            impl From<$signed> for Value {
                fn from(value: $signed) -> Value {
                    Value::from(i64::from(value))
                }
            }
            impl From<$signed> for crate::NewValue {
                fn from(value: $signed) -> crate::NewValue {
                    crate::NewValue::Int(i64::from(value))
                }
            }
        )*
        $(
            impl From<$unsigned> for Value {
                fn from(value: $unsigned) -> Value {
                    Value::from(u64::from(value))
                }
            }
            impl From<$unsigned> for crate::NewValue {
                fn from(value: $unsigned) -> crate::NewValue {
                    crate::NewValue::from(u64::from(value))
                }
            }
        )*
    };
}

from_integer!(i8, i16, i32 ; u8, u16, u32);

impl From<u64> for crate::NewValue {
    /// Values above [`i64::MAX`] keep every digit: they are written as their
    /// decimal literal rather than being narrowed into the `Int` variant.
    fn from(value: u64) -> crate::NewValue {
        match i64::try_from(value) {
            Ok(narrowed) => crate::NewValue::Int(narrowed),
            Err(_) => crate::NewValue::Node(Value::from(value)),
        }
    }
}

impl From<usize> for Value {
    fn from(value: usize) -> Value {
        Value::from(value as u64)
    }
}

impl From<usize> for crate::NewValue {
    fn from(value: usize) -> crate::NewValue {
        crate::NewValue::from(value as u64)
    }
}

/// Replaces a non-finite float with `null`, so the constructors above never
/// have to report [`crate::JsonError::NonFiniteNumber`] back to a caller
/// handing them plain Rust data.
fn json_scalar(value: NewValue) -> NewValue {
    match value {
        NewValue::Float(float) if !float.is_finite() => NewValue::Null,
        other => other,
    }
}

/// A value holding the number written as `literal`, which the caller has
/// already formatted as JSON.
fn number(literal: &str) -> Value {
    scalar(|arena| Node::OwnedNumber(arena.alloc_text(literal.as_bytes())))
}

/// A value whose root is one scalar node, in an arena of its own.
fn scalar(build: impl FnOnce(&mut Arena) -> Node) -> Value {
    let mut arena = Arena::new(Bytes::new(), 1);
    let node = build(&mut arena);
    let root = arena.push_node(node);
    Document::rooted(arena, root).root_handle()
}
