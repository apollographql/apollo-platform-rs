use crate::config::CorsConfigError;
use apollo_configuration::ErrorCollector;
use apollo_configuration::Validate;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;
use std::fmt;
use std::fmt::Display;
use std::marker::PhantomData;
use std::ops::Deref;
use std::str::FromStr as _;

/// An Origin configuration value.
///
/// An HTTP origin is a schema + hostname + port. Origins must not have a trailing slash, which is
/// part of the path.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct Origin(String);

impl Validate for Origin {
    fn validate(&self, mut errors: apollo_configuration::ErrorCollector<'_>) {
        if self.0.ends_with('/') {
            let span = errors.span();
            errors.report(CorsConfigError::TrailingSlashInOrigin { label: span });
        }

        if http::HeaderValue::from_str(&self.0).is_err() {
            let span = errors.span();
            errors.report(CorsConfigError::InvalidOrigin { label: span });
        }
    }
}

impl Deref for Origin {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl PartialEq<str> for Origin {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<String> for Origin {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for Origin {
    fn from(value: &str) -> Self {
        Self::from(value.to_string())
    }
}

/// An HTTP method configuration value.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct Method(String);

impl Validate for Method {
    fn validate(&self, mut errors: apollo_configuration::ErrorCollector<'_>) {
        if http::Method::from_str(&self.0).is_err() {
            let span = errors.span();
            errors.report(CorsConfigError::InvalidMethod { label: span });
        }
    }
}

impl PartialEq<str> for Method {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<String> for Method {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for Method {
    fn from(value: &str) -> Self {
        Self::from(value.to_string())
    }
}

/// An HTTP header name configuration value.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
pub struct HeaderName(String);

impl Validate for HeaderName {
    fn validate(&self, mut errors: apollo_configuration::ErrorCollector<'_>) {
        if http::HeaderName::from_str(&self.0).is_err() {
            let span = errors.span();
            errors.report(CorsConfigError::InvalidHeaderName { label: span });
        }
    }
}

impl PartialEq<str> for HeaderName {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl Display for HeaderName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<String> for HeaderName {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for HeaderName {
    fn from(value: &str) -> Self {
        Self::from(value.to_string())
    }
}

const WILDCARD: &str = "*";

/// A value that can be either a wildcard "*", or an allowlist of values, as used by multiple CORS
/// headers.
#[derive(Debug, Clone)]
pub enum ListOrAny<T> {
    /// Use the wildcard value.
    Any,
    /// Allow a limited set of values.
    Allowlist(Vec<T>),
}

impl<T> ListOrAny<T> {
    /// Returns true if `self` is the "*" wildcard.
    pub(crate) fn is_any(&self) -> bool {
        matches!(self, ListOrAny::Any)
    }

    /// Returns true if the given value matches the allow list, or if `self` is the "*" wildcard.
    pub(crate) fn matches<V>(&self, value: &V) -> bool
    where
        V: ?Sized,
        T: PartialEq<V>,
    {
        match self {
            ListOrAny::Any => true,
            ListOrAny::Allowlist(list) => list.iter().any(|allowed| allowed == value),
        }
    }

    /// Returns true if `self` is an empty allow list (meaning it does not allow anything).
    pub(crate) fn is_empty(&self) -> bool {
        matches!(self, ListOrAny::Allowlist(list) if list.is_empty())
    }
}

impl<T> serde::Serialize for ListOrAny<T>
where
    T: serde::Serialize,
{
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self {
            ListOrAny::Any => serializer.serialize_str(WILDCARD),
            ListOrAny::Allowlist(list) => serializer.collect_seq(list.iter()),
        }
    }
}

struct WildcardableListVisitor<T>(PhantomData<T>);
impl<'de, T> serde::de::Visitor<'de> for WildcardableListVisitor<T>
where
    T: serde::Deserialize<'de>,
{
    type Value = ListOrAny<T>;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str(r#"the wildcard * or a list of values"#)
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        if v == WILDCARD {
            Ok(ListOrAny::Any)
        } else {
            Err(E::invalid_value(serde::de::Unexpected::Str(v), &self))
        }
    }

    fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
    where
        A: serde::de::SeqAccess<'de>,
    {
        let mut list = vec![];
        while let Some(value) = seq.next_element::<T>()? {
            list.push(value);
        }
        Ok(ListOrAny::Allowlist(list))
    }
}

impl<'de, T> serde::Deserialize<'de> for ListOrAny<T>
where
    T: serde::Deserialize<'de>,
{
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_any(WildcardableListVisitor(PhantomData::<T>))
    }
}

impl<T> Validate for ListOrAny<T>
where
    T: Validate + std::ops::Deref,
    // A little insane, but: ListOrAny is typically used with owned values, and not all of
    // them implement `PartialEq<str>` (for example, the Method type in apollo-configuration).
    // We instead rely on all types _dereferencing_ to a type that can be compared with `str`;
    // whether it's dereferencing to a `&String` or `&str`.
    <T as std::ops::Deref>::Target: PartialEq<str>,
{
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        let ListOrAny::Allowlist(values) = self else {
            return;
        };

        for (index, value) in values.iter().enumerate() {
            let mut errors = errors.nest(index);

            if value.deref() == WILDCARD {
                let span = errors.span();
                errors.report(CorsConfigError::WildcardInList { label: span });
            }

            value.validate(errors);
        }
    }
}

impl<T> From<Vec<T>> for ListOrAny<T> {
    fn from(value: Vec<T>) -> Self {
        Self::Allowlist(value)
    }
}

impl<T> Default for ListOrAny<T> {
    fn default() -> Self {
        Self::Allowlist(vec![])
    }
}

impl<T> Display for ListOrAny<T>
where
    T: Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Any => f.write_str("*"),
            Self::Allowlist(list) => {
                for (index, element) in list.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{element}")?;
                }
                Ok(())
            }
        }
    }
}

impl<T> JsonSchema for ListOrAny<T>
where
    T: JsonSchema,
{
    fn schema_id() -> std::borrow::Cow<'static, str> {
        format!("ListOrAny<{}>", T::schema_id()).into()
    }

    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("{}OrAny", T::schema_id()).into()
    }

    fn inline_schema() -> bool {
        true
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "oneOf": [
                { "const": WILDCARD },
                Vec::<T>::json_schema(generator)
            ],
        })
    }
}
