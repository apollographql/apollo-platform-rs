//! Provider building from configuration.

mod logs;
mod metrics;
mod traces;

pub use logs::build_logger_provider;
pub use metrics::build_meter_provider;
pub use traces::build_tracer_provider;

#[cfg(feature = "otlp")]
use crate::config::HeaderMap;
#[cfg(feature = "otlp")]
use crate::error::InitError;

#[cfg(feature = "otlp")]
impl TryFrom<&HeaderMap> for tonic::metadata::MetadataMap {
    type Error = InitError;

    fn try_from(headers: &HeaderMap) -> Result<Self, Self::Error> {
        use tonic::metadata::{AsciiMetadataKey, AsciiMetadataValue, MetadataMap};

        let mut metadata = MetadataMap::new();
        for (key, value) in headers.iter() {
            let key: AsciiMetadataKey = key.parse().map_err(|e| InitError::Exporter {
                exporter: "otlp".to_string(),
                reason: format!("Invalid header name '{key}': {e}"),
            })?;
            let value: AsciiMetadataValue = value.parse().map_err(|e| InitError::Exporter {
                exporter: "otlp".to_string(),
                reason: format!("Invalid header value: {e}"),
            })?;
            metadata.insert(key, value);
        }
        Ok(metadata)
    }
}
