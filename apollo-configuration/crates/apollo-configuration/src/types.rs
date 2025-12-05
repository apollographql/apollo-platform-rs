//! Parse/deserialize helper types for use in configuration, with the `#[config(with)]` attribute.

use schemars::JsonSchema;
use schemars::json_schema;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::Serializer;

/// Parse and serialize a [`std::time::Duration`] in a human-readable and -writable format. For all
/// supported syntax, see [`humantime::parse_duration`].
///
/// ## Example
///
/// ```rust
/// use std::time::Duration;
/// use apollo_configuration::configuration;
/// use apollo_configuration::parse_yaml;
///
/// #[configuration]
/// struct MyConfig {
///     #[config(with = apollo_configuration::types::Duration)]
///     timeout: Duration,
/// }
///
/// let options = Default::default();
///
/// let config: MyConfig = parse_yaml("timeout: 500ms", &options).expect("should parse");
/// assert_eq!(config.timeout, Duration::from_millis(500));
///
/// // Integers without unit are _not_ valid!
/// parse_yaml::<MyConfig>("timeout: 20", &options).expect_err("should not parse");
/// ```
///
/// [`humantime::parse_duration`]: humantime_serde::humantime::parse_duration
pub struct Duration {
    _priv: (),
}

impl Duration {
    pub fn serialize<T, S>(d: &T, s: S) -> Result<S::Ok, S::Error>
    where
        for<'a> humantime_serde::Serde<&'a T>: Serialize,
        S: Serializer,
    {
        humantime_serde::serialize(d, s)
    }

    pub fn deserialize<'a, T, D>(d: D) -> Result<T, D::Error>
    where
        humantime_serde::Serde<T>: Deserialize<'a>,
        D: Deserializer<'a>,
    {
        humantime_serde::deserialize(d)
    }
}

impl JsonSchema for Duration {
    fn schema_id() -> std::borrow::Cow<'static, str> {
        "apollo-configuration:Duration".into()
    }
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Duration".into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        // TODO: maybe it can be more helpful?
        json_schema!({ "type": "string" })
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration_macros::configuration;

    use crate::parse_yaml;

    #[test]
    fn duration() {
        #[configuration(crate = crate)]
        struct MyConfig {
            #[config(with = crate::types::Duration)]
            timeout: std::time::Duration,
        }

        let config: MyConfig =
            parse_yaml("timeout: 500ms", &Default::default()).expect("should parse");
        assert_eq!(config.timeout, std::time::Duration::from_millis(500));

        let config: MyConfig =
            parse_yaml("timeout: 30.3s", &Default::default()).expect("should parse");
        assert_eq!(
            config.timeout,
            std::time::Duration::from_secs(30) + std::time::Duration::from_millis(300)
        );

        let config: MyConfig =
            parse_yaml("timeout: 30s 300ms", &Default::default()).expect("should parse");
        assert_eq!(
            config.timeout,
            std::time::Duration::from_secs(30) + std::time::Duration::from_millis(300)
        );

        parse_yaml::<MyConfig>("timeout: 20", &Default::default())
            .expect_err("number without unit should not parse");
        parse_yaml::<MyConfig>("timeout: not a number", &Default::default())
            .expect_err("arbitrary text should not parse");
        parse_yaml::<MyConfig>("timeout: { secs: 5, nanos: 500 } ", &Default::default())
            .expect_err("std::time::Duration serialization should not parse");
    }

    #[test]
    fn duration_opt() {
        #[configuration(crate = crate)]
        struct MyConfig {
            #[config(with = crate::types::Duration)]
            timeout: Option<std::time::Duration>,
        }

        let config: MyConfig =
            parse_yaml("timeout: 500ms", &Default::default()).expect("should parse");
        assert_eq!(config.timeout, Some(std::time::Duration::from_millis(500)));

        let config: MyConfig = parse_yaml("timeout:", &Default::default()).expect("should parse");
        assert_eq!(config.timeout, None);

        parse_yaml::<MyConfig>("timeout: 20", &Default::default())
            .expect_err("number without unit should not parse");
    }
}
