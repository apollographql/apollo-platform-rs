//! Core telemetry management.
//!
//! This module provides the [`Telemetry`] struct for unified management of
//! OpenTelemetry traces, metrics, and logs providers.
//!
//! # Getting Started
//!
//! Use [`Telemetry::builder()`] to create a telemetry instance with custom
//! configuration, or [`Telemetry::new()`] for configuration-only setup.
//!
//! # Example
//!
//! ```no_run
//! use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! // Create from configuration
//! let telemetry = Telemetry::new(OpenTelemetryConfig::default())?;
//!
//! // Or use builder for custom setup
//! let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
//!     .with_global_tracer_provider()
//!     .with_global_meter_provider()
//!     .build()?;
//! # Ok(())
//! # }
//! ```

use opentelemetry::global;
use opentelemetry_sdk::logs::{LoggerProviderBuilder, SdkLoggerProvider};
use opentelemetry_sdk::metrics::{Instrument, MeterProviderBuilder, SdkMeterProvider, Stream};
use opentelemetry_sdk::trace::{
    SdkTracerProvider, SpanExporter, SpanProcessor, TracerProviderBuilder,
};

use crate::InitError;
use crate::config::OpenTelemetryConfig;

/// Builder for configuring and creating a [`Telemetry`] instance.
///
/// Use this builder to combine configuration-based setup with programmatic
/// customization. Exporters and processors added via the builder are used
/// in addition to those specified in the configuration.
///
/// # Example
///
/// ```no_run
/// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let config = OpenTelemetryConfig::default();
///
/// let telemetry = Telemetry::builder(config)
///     .with_global_tracer_provider()
///     .with_global_meter_provider()
///     .build()?;
/// # Ok(())
/// # }
/// ```
pub struct TelemetryBuilder {
    config: OpenTelemetryConfig,
    set_global_tracer: bool,
    set_global_meter: bool,
    tracer_builder: Option<TracerProviderBuilder>,
    meter_builder: Option<MeterProviderBuilder>,
    logger_builder: Option<LoggerProviderBuilder>,
}

impl TelemetryBuilder {
    /// Create a new builder with the given configuration.
    pub fn new(config: OpenTelemetryConfig) -> Self {
        Self {
            config,
            set_global_tracer: false,
            set_global_meter: false,
            tracer_builder: None,
            meter_builder: None,
            logger_builder: None,
        }
    }

    /// Register the tracer provider as the global tracer provider.
    ///
    /// This allows using `opentelemetry::global::tracer()` to obtain tracers
    /// anywhere in your application.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    /// use opentelemetry::global;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
    ///     .with_global_tracer_provider()
    ///     .build()?;
    ///
    /// // Now you can get tracers from anywhere
    /// let tracer = global::tracer("my-component");
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_global_tracer_provider(mut self) -> Self {
        self.set_global_tracer = true;
        self
    }

    /// Register the meter provider as the global meter provider.
    ///
    /// This allows using `opentelemetry::global::meter()` to obtain meters
    /// anywhere in your application.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    /// use opentelemetry::global;
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
    ///     .with_global_meter_provider()
    ///     .build()?;
    ///
    /// // Now you can get meters from anywhere
    /// let meter = global::meter("my-component");
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_global_meter_provider(mut self) -> Self {
        self.set_global_meter = true;
        self
    }

    // --- Tracer configuration ---

    /// Add a custom span processor to the tracer provider.
    ///
    /// Span processors receive spans as they are started and ended, allowing
    /// for custom processing logic such as filtering, enrichment, or routing
    /// to multiple exporters.
    ///
    /// This is added in addition to any processors configured via the
    /// configuration file.
    pub fn with_span_processor<T: SpanProcessor + 'static>(mut self, processor: T) -> Self {
        let builder = self
            .tracer_builder
            .take()
            .unwrap_or_else(SdkTracerProvider::builder);
        self.tracer_builder = Some(builder.with_span_processor(processor));
        self
    }

    /// Add a span exporter with batch processing.
    ///
    /// Batch processing buffers spans and exports them in batches, which is
    /// more efficient for production use. This is the recommended approach
    /// for most applications.
    ///
    /// This is added in addition to any exporters configured via the
    /// configuration file.
    ///
    /// # Example
    ///
    /// ```ignore
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    /// use opentelemetry_otlp::SpanExporter;
    ///
    /// let exporter = SpanExporter::builder()
    ///     .with_http()
    ///     .with_endpoint("http://localhost:4318")
    ///     .build()
    ///     .unwrap();
    ///
    /// let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
    ///     .with_batch_span_exporter(exporter)
    ///     .build()
    ///     .unwrap();
    /// ```
    pub fn with_batch_span_exporter<T: SpanExporter + 'static>(mut self, exporter: T) -> Self {
        let builder = self
            .tracer_builder
            .take()
            .unwrap_or_else(SdkTracerProvider::builder);
        self.tracer_builder = Some(builder.with_batch_exporter(exporter));
        self
    }

    /// Add a span exporter with simple (synchronous) processing.
    ///
    /// Simple processing exports spans immediately as they complete. This is
    /// useful for development and debugging but may impact performance in
    /// production.
    ///
    /// This is added in addition to any exporters configured via the
    /// configuration file.
    pub fn with_simple_span_exporter<T: SpanExporter + 'static>(mut self, exporter: T) -> Self {
        let builder = self
            .tracer_builder
            .take()
            .unwrap_or_else(SdkTracerProvider::builder);
        self.tracer_builder = Some(builder.with_simple_exporter(exporter));
        self
    }

    // --- Meter configuration ---

    /// Add a metric view for customizing metric aggregation.
    ///
    /// Views allow you to customize how metrics are collected and reported.
    /// The view function receives instrument metadata and can return a
    /// [`Stream`] configuration to modify the instrument's behavior.
    ///
    /// Return `Some(Stream)` to apply customizations, or `None` to use
    /// the default behavior.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    /// use opentelemetry_sdk::metrics::{Instrument, Stream};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
    ///     .with_view(|instrument: &Instrument| {
    ///         // Customize high-cardinality metrics
    ///         if instrument.name().contains("debug") {
    ///             Some(Stream::default())
    ///         } else {
    ///             None // Use default behavior
    ///         }
    ///     })
    ///     .build()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn with_view<F>(mut self, view: F) -> Self
    where
        F: Fn(&Instrument) -> Option<Stream> + Send + Sync + 'static,
    {
        let builder = self
            .meter_builder
            .take()
            .unwrap_or_else(SdkMeterProvider::builder);
        self.meter_builder = Some(builder.with_view(view));
        self
    }

    // --- Logger configuration ---

    /// Add a log exporter with batch processing.
    ///
    /// Batch processing buffers log records and exports them in batches,
    /// which is more efficient for production use.
    ///
    /// This is added in addition to any exporters configured via the
    /// configuration file.
    pub fn with_batch_log_exporter<T>(mut self, exporter: T) -> Self
    where
        T: opentelemetry_sdk::logs::LogExporter + 'static,
    {
        let builder = self
            .logger_builder
            .take()
            .unwrap_or_else(SdkLoggerProvider::builder);
        self.logger_builder = Some(builder.with_batch_exporter(exporter));
        self
    }

    /// Add a log exporter with simple (synchronous) processing.
    ///
    /// Simple processing exports log records immediately. This is useful
    /// for development and debugging but may impact performance in production.
    ///
    /// This is added in addition to any exporters configured via the
    /// configuration file.
    pub fn with_simple_log_exporter<T>(mut self, exporter: T) -> Self
    where
        T: opentelemetry_sdk::logs::LogExporter + 'static,
    {
        let builder = self
            .logger_builder
            .take()
            .unwrap_or_else(SdkLoggerProvider::builder);
        self.logger_builder = Some(builder.with_simple_exporter(exporter));
        self
    }

    /// Build the [`Telemetry`] instance.
    ///
    /// This initializes the OpenTelemetry providers based on the configuration
    /// and any programmatic customizations. Providers are only created if
    /// they are configured or have programmatic additions.
    ///
    /// # Errors
    ///
    /// Returns an error if exporter initialization fails (e.g., invalid
    /// endpoint, missing credentials, or required feature not enabled).
    #[cfg(feature = "otlp")]
    pub fn build(self) -> Result<Telemetry, InitError> {
        use crate::providers;

        // If disabled, return empty telemetry
        if self.config.disabled == Some(true) {
            return Ok(Telemetry {
                tracer_provider: None,
                meter_provider: None,
                logger_provider: None,
            });
        }

        // Build tracer provider
        let tracer_provider =
            if self.config.tracer_provider.is_some() || self.tracer_builder.is_some() {
                let builder = self
                    .tracer_builder
                    .unwrap_or_else(SdkTracerProvider::builder);
                Some(providers::traces::build_tracer_provider(
                    &self.config,
                    builder,
                )?)
            } else {
                None
            };

        // Build meter provider
        let meter_provider = if self.config.meter_provider.is_some() || self.meter_builder.is_some()
        {
            let builder = self.meter_builder.unwrap_or_else(SdkMeterProvider::builder);
            Some(providers::metrics::build_meter_provider(
                &self.config,
                builder,
            )?)
        } else {
            None
        };

        // Build logger provider
        let logger_provider =
            if self.config.logger_provider.is_some() || self.logger_builder.is_some() {
                let builder = self
                    .logger_builder
                    .unwrap_or_else(SdkLoggerProvider::builder);
                Some(providers::logs::build_logger_provider(
                    &self.config,
                    builder,
                )?)
            } else {
                None
            };

        // Set global providers if requested
        if self.set_global_tracer
            && let Some(ref provider) = tracer_provider
        {
            global::set_tracer_provider(provider.clone());
        }

        if self.set_global_meter
            && let Some(ref provider) = meter_provider
        {
            global::set_meter_provider(provider.clone());
        }

        Ok(Telemetry {
            tracer_provider,
            meter_provider,
            logger_provider,
        })
    }

    /// Build the [`Telemetry`] instance (without OTLP feature).
    ///
    /// Without the `otlp` feature, only programmatic exporters can be used.
    /// Configuration-based exporters require the `otlp` feature.
    #[cfg(not(feature = "otlp"))]
    pub fn build(self) -> Result<Telemetry, InitError> {
        // If disabled, return empty telemetry
        if self.config.disabled == Some(true) {
            return Ok(Telemetry {
                tracer_provider: None,
                meter_provider: None,
                logger_provider: None,
            });
        }

        // Build tracer provider (only from programmatic builders)
        let tracer_provider = self.tracer_builder.map(|builder| builder.build());

        // Build meter provider (only from programmatic builders)
        let meter_provider = self.meter_builder.map(|builder| builder.build());

        // Build logger provider (only from programmatic builders)
        let logger_provider = self.logger_builder.map(|builder| builder.build());

        // Set global providers if requested
        if self.set_global_tracer
            && let Some(ref provider) = tracer_provider
        {
            global::set_tracer_provider(provider.clone());
        }

        if self.set_global_meter
            && let Some(ref provider) = meter_provider
        {
            global::set_meter_provider(provider.clone());
        }

        Ok(Telemetry {
            tracer_provider,
            meter_provider,
            logger_provider,
        })
    }
}

/// Unified telemetry management for traces, metrics, and logs.
///
/// This struct holds the OpenTelemetry providers and ensures proper shutdown
/// when dropped. Create an instance at application startup and keep it alive
/// for the duration of your application.
///
/// # Lifecycle
///
/// - Create at application startup using [`Telemetry::new()`] or [`Telemetry::builder()`]
/// - Keep the instance alive (e.g., in your main function or as application state)
/// - Providers automatically shut down when `Telemetry` is dropped
/// - For explicit shutdown control, call [`Telemetry::shutdown()`]
///
/// # Example
///
/// ```no_run
/// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// // Initialize at startup
/// let telemetry = Telemetry::new(OpenTelemetryConfig::default())?;
///
/// // Access providers if needed
/// if let Some(tracer_provider) = telemetry.tracer_provider() {
///     // Use the tracer provider directly
/// }
///
/// // Telemetry shuts down automatically when dropped
/// # Ok(())
/// # }
/// ```
pub struct Telemetry {
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
    logger_provider: Option<SdkLoggerProvider>,
}

impl Telemetry {
    /// Create a builder for configuring telemetry.
    ///
    /// Use the builder when you need to add custom exporters, processors,
    /// or views programmatically.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let telemetry = Telemetry::builder(OpenTelemetryConfig::default())
    ///     .with_global_tracer_provider()
    ///     .build()?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn builder(config: OpenTelemetryConfig) -> TelemetryBuilder {
        TelemetryBuilder::new(config)
    }

    /// Create telemetry directly from configuration.
    ///
    /// This is a convenience method equivalent to `Telemetry::builder(config).build()`.
    /// Use [`Telemetry::builder()`] instead if you need to add custom exporters
    /// or processors.
    ///
    /// # Example
    ///
    /// ```no_run
    /// use apollo_opentelemetry::{OpenTelemetryConfig, Telemetry};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let config = OpenTelemetryConfig::default();
    /// let telemetry = Telemetry::new(config)?;
    /// # Ok(())
    /// # }
    /// ```
    pub fn new(config: OpenTelemetryConfig) -> Result<Self, InitError> {
        TelemetryBuilder::new(config).build()
    }

    /// Get a reference to the tracer provider, if tracing is enabled.
    ///
    /// Returns `None` if no tracer configuration was provided and no
    /// span exporters were added programmatically.
    pub fn tracer_provider(&self) -> Option<&SdkTracerProvider> {
        self.tracer_provider.as_ref()
    }

    /// Get a reference to the meter provider, if metrics are enabled.
    ///
    /// Returns `None` if no meter configuration was provided and no
    /// metric views were added programmatically.
    pub fn meter_provider(&self) -> Option<&SdkMeterProvider> {
        self.meter_provider.as_ref()
    }

    /// Get a reference to the logger provider, if logging is enabled.
    ///
    /// Returns `None` if no logger configuration was provided and no
    /// log exporters were added programmatically.
    pub fn logger_provider(&self) -> Option<&SdkLoggerProvider> {
        self.logger_provider.as_ref()
    }

    /// Explicitly shut down all telemetry providers.
    ///
    /// This flushes any buffered telemetry data and releases resources.
    /// It is called automatically when the `Telemetry` instance is dropped,
    /// but can be called explicitly for more control over shutdown timing.
    ///
    /// After calling `shutdown()`, the providers are no longer available
    /// and subsequent calls to `tracer_provider()`, `meter_provider()`,
    /// and `logger_provider()` will return `None`.
    pub fn shutdown(&mut self) {
        // Shutdown order: traces first, then metrics, then logs
        if let Some(provider) = self.tracer_provider.take() {
            let _ = provider.shutdown();
        }

        if let Some(provider) = self.meter_provider.take() {
            let _ = provider.shutdown();
        }

        if let Some(provider) = self.logger_provider.take() {
            let _ = provider.shutdown();
        }
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use apollo_configuration::parse_yaml;

    use super::*;

    #[test]
    fn build_empty_config() {
        let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
        let telemetry = Telemetry::new(config).unwrap();

        assert!(telemetry.tracer_provider().is_none());
        assert!(telemetry.meter_provider().is_none());
        assert!(telemetry.logger_provider().is_none());
    }

    #[test]
    fn build_disabled_config() {
        let config: OpenTelemetryConfig = parse_yaml(
            indoc::indoc! {"
                disabled: true
                tracer_provider:
                  processors:
                    - batch:
                        exporter:
                          otlp_http:
                            endpoint: http://localhost:4318
            "},
            &Default::default(),
        )
        .unwrap();

        let telemetry = Telemetry::new(config).unwrap();

        // Disabled config should have no providers
        assert!(telemetry.tracer_provider().is_none());
        assert!(telemetry.meter_provider().is_none());
        assert!(telemetry.logger_provider().is_none());
    }

    #[test]
    fn builder_with_global_tracer_flag() {
        let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
        let builder = Telemetry::builder(config).with_global_tracer_provider();
        let telemetry = builder.build().unwrap();
        assert!(telemetry.tracer_provider().is_none());
    }

    #[test]
    fn builder_with_global_meter_flag() {
        let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
        let builder = Telemetry::builder(config).with_global_meter_provider();
        let telemetry = builder.build().unwrap();
        assert!(telemetry.meter_provider().is_none());
    }

    #[test]
    fn shutdown_clears_providers() {
        let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
        let mut telemetry = Telemetry::new(config).unwrap();

        telemetry.shutdown();

        assert!(telemetry.tracer_provider().is_none());
        assert!(telemetry.meter_provider().is_none());
        assert!(telemetry.logger_provider().is_none());
    }

    #[test]
    fn shutdown_is_idempotent() {
        let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
        let mut telemetry = Telemetry::new(config).unwrap();

        telemetry.shutdown();
        telemetry.shutdown(); // Should not panic

        assert!(telemetry.tracer_provider().is_none());
    }
}
