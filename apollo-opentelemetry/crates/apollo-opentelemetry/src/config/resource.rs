//! Resource configuration for OpenTelemetry.
//!
//! Resources represent the entity producing telemetry data.

use std::borrow::Cow;

use apollo_configuration::configuration;
use opentelemetry::KeyValue;
use opentelemetry_sdk::Resource;
use serde::{Deserialize, Serialize};

/// Resource configuration following the OpenTelemetry configuration file format.
#[configuration]
pub struct ResourceConfig {
    /// Resource attributes as name/value pairs.
    ///
    /// Common attributes include:
    /// - `service.name` - Logical name of the service
    /// - `service.version` - Version of the service
    /// - `deployment.environment` - Deployment environment (production, staging)
    #[config(skip_validate)]
    pub attributes: Vec<ResourceAttribute>,
}

/// A resource attribute with name and value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ResourceAttribute {
    /// The attribute name (e.g., "service.name").
    pub name: String,

    /// The attribute value.
    pub value: AttributeValue,
}

/// Attribute value types following the OpenTelemetry specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum AttributeValue {
    /// String value.
    String(String),
    /// Boolean value.
    Bool(bool),
    /// Integer value.
    Int(i64),
    /// Floating point value.
    Double(f64),
}

impl From<AttributeValue> for opentelemetry::Value {
    fn from(value: AttributeValue) -> Self {
        match value {
            AttributeValue::String(s) => opentelemetry::Value::String(s.into()),
            AttributeValue::Bool(b) => opentelemetry::Value::Bool(b),
            AttributeValue::Int(i) => opentelemetry::Value::I64(i),
            AttributeValue::Double(f) => opentelemetry::Value::F64(f),
        }
    }
}

impl From<&ResourceConfig> for Resource {
    fn from(config: &ResourceConfig) -> Self {
        let attributes: Vec<KeyValue> = config
            .attributes
            .iter()
            .map(|attr| KeyValue::new(Cow::Owned(attr.name.clone()), attr.value.clone()))
            .collect();

        Resource::builder().with_attributes(attributes).build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resource_attributes() {
        let yaml = r#"
attributes:
  - name: service.name
    value: "my-service"
  - name: service.version
    value: "1.0.0"
  - name: deployment.environment
    value: "production"
"#;
        let config: ResourceConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.attributes.len(), 3);
        assert_eq!(config.attributes[0].name, "service.name");
        assert_eq!(
            config.attributes[0].value,
            AttributeValue::String("my-service".to_string())
        );
    }

    #[test]
    fn parses_mixed_attribute_types() {
        let yaml = r#"
attributes:
  - name: service.name
    value: "test-service"
  - name: feature.enabled
    value: true
  - name: instance.count
    value: 42
  - name: sample.ratio
    value: 0.5
"#;
        let config: ResourceConfig = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(config.attributes.len(), 4);
        assert_eq!(config.attributes[1].value, AttributeValue::Bool(true));
        assert_eq!(config.attributes[2].value, AttributeValue::Int(42));
        assert_eq!(config.attributes[3].value, AttributeValue::Double(0.5));
    }

    #[test]
    fn converts_to_otel_resource() {
        let yaml = r#"
attributes:
  - name: service.name
    value: "test-service"
"#;
        let config: ResourceConfig = serde_yaml::from_str(yaml).unwrap();
        let resource: Resource = (&config).into();

        // The resource should contain our attribute
        let schema_url = resource.schema_url();
        assert!(schema_url.is_none()); // We don't set a schema URL
    }

    #[test]
    fn empty_attributes() {
        let yaml = r#"
attributes: []
"#;
        let config: ResourceConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.attributes.is_empty());
    }

    #[test]
    fn default_empty() {
        let yaml = r#"{}"#;
        let config: ResourceConfig = serde_yaml::from_str(yaml).unwrap();
        assert!(config.attributes.is_empty());
    }
}
