//! Exporter configuration types.
//!
//! This module provides first-class enum variants for exporters rather than
//! using OTel's `distribution` extension block.

mod console;
mod datadog;
mod datadog_otlp;
mod grafana_cloud;
mod honeycomb;
mod new_relic;
mod otlp;

pub(crate) use console::ConsoleExporterConfig;
pub(crate) use datadog::DatadogExporterConfig;
pub(crate) use datadog_otlp::{DatadogOtlpGrpcExporterConfig, DatadogOtlpHttpExporterConfig};
pub(crate) use grafana_cloud::GrafanaCloudExporterConfig;
pub(crate) use honeycomb::{HoneycombGrpcExporterConfig, HoneycombHttpExporterConfig};
pub(crate) use new_relic::{NewRelicGrpcExporterConfig, NewRelicHttpExporterConfig};
#[cfg(feature = "otlp")]
pub(crate) use otlp::Header;
pub(crate) use otlp::{OtlpGrpcExporterConfig, OtlpHttpExporterConfig};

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
    /// Datadog OTLP direct intake over HTTP (agentless).
    DatadogOtlpHttp(DatadogOtlpHttpExporterConfig),
    /// Datadog OTLP direct intake over gRPC (agentless).
    DatadogOtlpGrpc(DatadogOtlpGrpcExporterConfig),
    /// New Relic over HTTP.
    NewRelicHttp(NewRelicHttpExporterConfig),
    /// New Relic over gRPC.
    NewRelicGrpc(NewRelicGrpcExporterConfig),
    /// Honeycomb over HTTP.
    HoneycombHttp(HoneycombHttpExporterConfig),
    /// Honeycomb over gRPC.
    HoneycombGrpc(HoneycombGrpcExporterConfig),
    /// Grafana Cloud OTLP exporter.
    GrafanaCloud(GrafanaCloudExporterConfig),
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
    /// Datadog OTLP direct intake over HTTP (agentless).
    DatadogOtlpHttp(DatadogOtlpHttpExporterConfig),
    /// Datadog OTLP direct intake over gRPC (agentless).
    DatadogOtlpGrpc(DatadogOtlpGrpcExporterConfig),
    /// New Relic over HTTP.
    NewRelicHttp(NewRelicHttpExporterConfig),
    /// New Relic over gRPC.
    NewRelicGrpc(NewRelicGrpcExporterConfig),
    /// Honeycomb over HTTP.
    HoneycombHttp(HoneycombHttpExporterConfig),
    /// Honeycomb over gRPC.
    HoneycombGrpc(HoneycombGrpcExporterConfig),
    /// Grafana Cloud OTLP exporter.
    GrafanaCloud(GrafanaCloudExporterConfig),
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
    /// Datadog OTLP direct intake over HTTP (agentless).
    DatadogOtlpHttp(DatadogOtlpHttpExporterConfig),
    /// Datadog OTLP direct intake over gRPC (agentless).
    DatadogOtlpGrpc(DatadogOtlpGrpcExporterConfig),
    /// New Relic over HTTP.
    NewRelicHttp(NewRelicHttpExporterConfig),
    /// New Relic over gRPC.
    NewRelicGrpc(NewRelicGrpcExporterConfig),
    /// Honeycomb over HTTP.
    HoneycombHttp(HoneycombHttpExporterConfig),
    /// Honeycomb over gRPC.
    HoneycombGrpc(HoneycombGrpcExporterConfig),
    /// Grafana Cloud OTLP exporter.
    GrafanaCloud(GrafanaCloudExporterConfig),
    /// Console exporter for debugging.
    Console(ConsoleExporterConfig),
}
