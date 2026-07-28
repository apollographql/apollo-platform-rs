use std::borrow::Cow;

use apollo_configuration::{Configuration, Validate};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// Configuration for the in-memory cache.
///
/// The const generic `DEFAULT_LIMIT` sets the default value for [`limit`](InMemoryConfig::limit)
/// when it is not provided in configuration. Define a type alias with the appropriate default
/// for your service:
///
/// ```rust
/// use apollo_cache_memory::InMemoryConfig;
///
/// // 256 entries by default, overridable from YAML.
/// type QueryPlanCacheConfig = InMemoryConfig<256>;
/// ```
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InMemoryConfig<const DEFAULT_LIMIT: u64> {
    /// Cache name, used as the `cache.name` attribute in telemetry.
    pub name: String,

    /// Maximum number of responses to keep in the cache.
    /// When not set, defaults to `DEFAULT_LIMIT`.
    #[serde(default)]
    pub limit: Option<u64>,
}

impl<const DEFAULT_LIMIT: u64> InMemoryConfig<DEFAULT_LIMIT> {
    pub(crate) fn resolved_limit(&self) -> u64 {
        self.limit.unwrap_or(DEFAULT_LIMIT)
    }
}

impl<const DEFAULT_LIMIT: u64> schemars::JsonSchema for InMemoryConfig<DEFAULT_LIMIT> {
    fn schema_name() -> Cow<'static, str> {
        Cow::Owned(format!("InMemoryConfig_{DEFAULT_LIMIT}"))
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let name_schema = Value::from(generator.subschema_for::<String>());

        let mut properties = Map::new();
        properties.insert("name".to_string(), name_schema);
        properties.insert(
            "limit".to_string(),
            json!({
                "description": format!("Maximum number of responses to keep in the cache. When not set, defaults to {DEFAULT_LIMIT}"),
                "default": DEFAULT_LIMIT,
                "type": ["integer", "null"],
                "minimum": 0
            }),
        );

        let mut schema = Map::new();
        schema.insert("type".to_string(), json!("object"));
        schema.insert("required".to_string(), json!(["name"]));
        schema.insert("additionalProperties".to_string(), json!(false));
        schema.insert("properties".to_string(), Value::Object(properties));

        schemars::Schema::from(schema)
    }
}

impl<const DEFAULT_LIMIT: u64> Validate for InMemoryConfig<DEFAULT_LIMIT> {}

impl<const DEFAULT_LIMIT: u64> Configuration for InMemoryConfig<DEFAULT_LIMIT> {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_snapshot() {
        let schema = schemars::schema_for!(InMemoryConfig<256>);
        insta::assert_json_snapshot!(schema);
    }

    #[test]
    fn resolved_limit_returns_default_when_not_set() {
        let config = InMemoryConfig::<256> {
            name: "test".to_string(),
            limit: None,
        };
        assert_eq!(config.resolved_limit(), 256);
        assert_eq!(config.name, "test");
    }

    #[test]
    fn resolved_limit_uses_override_when_set() {
        let config = InMemoryConfig::<256> {
            name: "test".to_string(),
            limit: Some(512),
        };
        assert_eq!(config.resolved_limit(), 512);
        assert_eq!(config.name, "test");
    }
}
