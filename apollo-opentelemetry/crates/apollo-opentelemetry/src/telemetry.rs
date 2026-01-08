//! Core telemetry management.

use opentelemetry::global;
#[cfg(feature = "tracing")]
use opentelemetry::trace::TracerProvider as _;
#[cfg(feature = "log")]
use opentelemetry_appender_log::OpenTelemetryLogBridge;
use opentelemetry_sdk::logs::SdkLoggerProvider;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::trace::SdkTracerProvider;
#[cfg(feature = "tracing")]
use tracing_subscriber::EnvFilter;
#[cfg(feature = "tracing")]
use tracing_subscriber::layer::SubscriberExt;
#[cfg(feature = "tracing")]
use tracing_subscriber::util::SubscriberInitExt;

use crate::config::OpenTelemetryConfig;
use crate::error::InitError;
use crate::providers;

/// Builder for configuring and creating a [`Telemetry`] instance.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry::{Telemetry, OpenTelemetryConfig};
///
/// let config = OpenTelemetryConfig::default();
/// let telemetry = Telemetry::builder(config)
///     .with_global_tracer_provider()
///     .with_global_meter_provider()
///     .with_log_bridge()
///     .with_tracing_bridge()
///     .build()?;
/// ```
pub struct TelemetryBuilder {
    config: OpenTelemetryConfig,
    set_global_tracer: bool,
    set_global_meter: bool,
    #[cfg(feature = "log")]
    setup_log_bridge: bool,
    #[cfg(feature = "tracing")]
    setup_tracing_bridge: bool,
}

impl TelemetryBuilder {
    /// Create a new builder with the given configuration.
    pub fn new(config: OpenTelemetryConfig) -> Self {
        Self {
            config,
            set_global_tracer: false,
            set_global_meter: false,
            #[cfg(feature = "log")]
            setup_log_bridge: false,
            #[cfg(feature = "tracing")]
            setup_tracing_bridge: false,
        }
    }

    /// Set the tracer provider as the global tracer provider.
    ///
    /// This allows using `opentelemetry::global::tracer()` to obtain tracers.
    pub fn with_global_tracer_provider(mut self) -> Self {
        self.set_global_tracer = true;
        self
    }

    /// Set the meter provider as the global meter provider.
    ///
    /// This allows using `opentelemetry::global::meter()` to obtain meters.
    pub fn with_global_meter_provider(mut self) -> Self {
        self.set_global_meter = true;
        self
    }

    /// Set up the `log` crate bridge to forward logs to OpenTelemetry.
    ///
    /// This installs an OpenTelemetry log appender as the global logger,
    /// allowing logs created with the `log` crate macros to be exported
    /// via OpenTelemetry.
    ///
    /// Requires the `log` feature.
    #[cfg(feature = "log")]
    pub fn with_log_bridge(mut self) -> Self {
        self.setup_log_bridge = true;
        self
    }

    /// Set up the `tracing` crate bridge to forward spans to OpenTelemetry.
    ///
    /// This installs a tracing subscriber with an OpenTelemetry layer,
    /// allowing spans and events created with the `tracing` crate to be
    /// exported via OpenTelemetry.
    ///
    /// Requires the `tracing` feature.
    #[cfg(feature = "tracing")]
    pub fn with_tracing_bridge(mut self) -> Self {
        self.setup_tracing_bridge = true;
        self
    }

    /// Build the [`Telemetry`] instance.
    ///
    /// This initializes the providers and sets up any requested bridges.
    pub fn build(self) -> Result<Telemetry, InitError> {
        // If disabled, return empty telemetry
        if self.config.disabled {
            return Ok(Telemetry {
                tracer_provider: None,
                meter_provider: None,
                logger_provider: None,
                owns_global_tracer: false,
            });
        }

        // Build providers based on configuration
        let tracer_provider = if !self.config.tracer_provider.processors.is_empty() {
            Some(providers::build_tracer_provider(&self.config)?)
        } else {
            None
        };

        let meter_provider = if !self.config.meter_provider.readers.is_empty() {
            Some(providers::build_meter_provider(&self.config)?)
        } else {
            None
        };

        let logger_provider = if !self.config.logger_provider.processors.is_empty() {
            Some(providers::build_logger_provider(&self.config)?)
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

        // Set up log bridge if requested
        #[cfg(feature = "log")]
        if self.setup_log_bridge
            && let Some(ref provider) = logger_provider
        {
            let bridge = OpenTelemetryLogBridge::new(provider);
            log::set_boxed_logger(Box::new(bridge)).map_err(|e| InitError::Bridge {
                bridge: "log".to_string(),
                reason: e.to_string(),
            })?;
            log::set_max_level(log::LevelFilter::Trace);
        }

        // Set up tracing bridge if requested
        #[cfg(feature = "tracing")]
        if self.setup_tracing_bridge
            && let Some(ref provider) = tracer_provider
        {
            let tracer = provider.tracer("apollo-telemetry");
            let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);
            let filter =
                EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

            tracing_subscriber::registry()
                .with(filter)
                .with(otel_layer)
                .try_init()
                .map_err(|e| InitError::Bridge {
                    bridge: "tracing".to_string(),
                    reason: e.to_string(),
                })?;
        }

        Ok(Telemetry {
            tracer_provider,
            meter_provider,
            logger_provider,
            owns_global_tracer: self.set_global_tracer,
        })
    }
}

/// Unified telemetry management for logs, metrics, and traces.
///
/// This struct holds the OpenTelemetry providers and ensures proper shutdown
/// when dropped. Create an instance at application startup and keep it alive
/// for the duration of your application.
///
/// # Example
///
/// ```ignore
/// use apollo_opentelemetry::{Telemetry, OpenTelemetryConfig};
///
/// let config = OpenTelemetryConfig::default();
/// let telemetry = Telemetry::builder(config)
///     .with_global_tracer_provider()
///     .with_tracing_bridge()
///     .build()?;
///
/// // Application runs...
///
/// // Telemetry is automatically shut down when dropped
/// drop(telemetry);
/// ```
pub struct Telemetry {
    tracer_provider: Option<SdkTracerProvider>,
    meter_provider: Option<SdkMeterProvider>,
    logger_provider: Option<SdkLoggerProvider>,
    owns_global_tracer: bool,
}

impl Telemetry {
    /// Create a builder for configuring telemetry.
    ///
    /// This is the recommended way to create a [`Telemetry`] instance.
    pub fn builder(config: OpenTelemetryConfig) -> TelemetryBuilder {
        TelemetryBuilder::new(config)
    }

    /// Create a new telemetry instance from configuration.
    ///
    /// This initializes the tracer, meter, and logger providers based on the
    /// provided configuration. Providers are only created if their respective
    /// telemetry signals are enabled in the configuration.
    ///
    /// For more control over initialization, use [`Telemetry::builder()`] instead.
    pub fn new(config: OpenTelemetryConfig) -> Result<Self, InitError> {
        TelemetryBuilder::new(config).build()
    }

    /// Get a reference to the tracer provider, if tracing is enabled.
    pub fn tracer_provider(&self) -> Option<&SdkTracerProvider> {
        self.tracer_provider.as_ref()
    }

    /// Get a reference to the meter provider, if metrics are enabled.
    pub fn meter_provider(&self) -> Option<&SdkMeterProvider> {
        self.meter_provider.as_ref()
    }

    /// Get a reference to the logger provider.
    pub fn logger_provider(&self) -> Option<&SdkLoggerProvider> {
        self.logger_provider.as_ref()
    }

    /// Explicitly shut down all telemetry providers.
    ///
    /// This is called automatically when the `Telemetry` instance is dropped,
    /// but can be called explicitly if you need to ensure shutdown completes
    /// before continuing.
    ///
    /// After calling this method, the providers are no longer available.
    pub fn shutdown(&mut self) {
        // Shutdown order: traces first (may reference metrics), then metrics, then logs
        if let Some(provider) = self.tracer_provider.take()
            && let Err(err) = provider.shutdown()
        {
            log::error!("Failed to shutdown tracer provider: {err}");
        }

        if let Some(provider) = self.meter_provider.take()
            && let Err(err) = provider.shutdown()
        {
            log::error!("Failed to shutdown meter provider: {err}");
        }

        if let Some(provider) = self.logger_provider.take()
            && let Err(err) = provider.shutdown()
        {
            log::error!("Failed to shutdown logger provider: {err}");
        }

        // Note: In OpenTelemetry 0.31+, we shut down the global providers by
        // shutting down the owned providers above. The global provider is a
        // clone of our local provider, so shutting down the local provider
        // also shuts down the global one.
        let _ = self.owns_global_tracer;
    }
}

impl Drop for Telemetry {
    fn drop(&mut self) {
        self.shutdown();
    }
}
