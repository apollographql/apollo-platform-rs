//! Exporter configuration types.
//!
//! This module provides first-class enum variants for exporters rather than
//! using OTel's `distribution` extension block.

mod console;
mod datadog;
mod otlp;

pub(crate) use console::ConsoleExporterConfig;
pub(crate) use datadog::DatadogExporterConfig;
pub(crate) use otlp::OtlpGrpcExporterConfig;
pub(crate) use otlp::OtlpHttpExporterConfig;

use apollo_configuration::configuration;

/// Span exporter configuration.
#[configuration]
pub(crate) enum SpanExporter {
    /// OTLP over HTTP (default port 4318).
    OtlpHttp(OtlpHttpExporterConfig),
    /// OTLP over gRPC (default port 4317).
    OtlpGrpc(OtlpGrpcExporterConfig),
    /// Datadog exporter.
    Datadog(DatadogExporterConfig),
    /// Console exporter for debugging.
    Console(ConsoleExporterConfig),
}

/// Metric exporter configuration.
#[configuration]
pub(crate) enum MetricExporter {
    /// OTLP over HTTP (default port 4318).
    OtlpHttp(OtlpHttpExporterConfig),
    /// OTLP over gRPC (default port 4317).
    OtlpGrpc(OtlpGrpcExporterConfig),
    /// Console exporter for debugging.
    Console(ConsoleExporterConfig),
}

/// Log exporter configuration.
#[configuration]
pub(crate) enum LogExporter {
    /// OTLP over HTTP (default port 4318).
    OtlpHttp(OtlpHttpExporterConfig),
    /// OTLP over gRPC (default port 4317).
    OtlpGrpc(OtlpGrpcExporterConfig),
    /// Console exporter for debugging.
    Console(ConsoleExporterConfig),
}
