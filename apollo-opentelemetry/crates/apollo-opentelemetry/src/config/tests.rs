//! Tests for OpenTelemetry configuration parsing.

use apollo_configuration::parse_yaml;

use crate::config::OpenTelemetryConfig;

#[test]
fn parse_minimal_config() {
    let config: OpenTelemetryConfig = parse_yaml("{}", &Default::default()).unwrap();
    assert!(config.disabled.is_none());
    assert!(config.tracer_provider.is_none());
}

#[test]
fn parse_disabled_config() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            disabled: true
        "},
        &Default::default(),
    )
    .unwrap();
    assert_eq!(config.disabled, Some(true));
}

#[test]
fn parse_otlp_http_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/traces
                        encoding: protobuf
                        compression: gzip
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert_eq!(provider.processors.len(), 1);
}

#[test]
fn parse_otlp_grpc_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      otlp_grpc:
                        endpoint: http://localhost:4317
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_datadog_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      datadog:
                        api_key: test-api-key
                        site: datadoghq.eu
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_datadog_otlp_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      datadog_otlp:
                        api_key: test-api-key
                        site: datadoghq.eu
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_new_relic_http_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      new_relic_http:
                        license_key: test-license-key
                        region: eu
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_honeycomb_http_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      honeycomb_http:
                        api_key: test-api-key
                        region: eu
                        dataset: my-dataset
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_grafana_cloud_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - batch:
                    exporter:
                      grafana_cloud:
                        instance_id: '123456'
                        api_key: glc_test_key
                        zone: prod-us-central-0
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_console_exporter() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - simple:
                    exporter:
                      console:
                        pretty_print: true
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_sampler_always_on() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              sampler: always_on
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(provider.sampler.is_some());
}

#[test]
fn parse_sampler_ratio() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              sampler:
                trace_id_ratio_based:
                  ratio: 0.5
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.tracer_provider.unwrap();
    assert!(provider.sampler.is_some());
}

#[test]
fn parse_sampler_ratio_invalid() {
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              sampler:
                trace_id_ratio_based:
                  ratio: 1.5
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("sampling ratio must be between 0.0 and 1.0"),
        "unexpected error: {err}"
    );
}

#[test]
fn parse_meter_provider() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            meter_provider:
              readers:
                - periodic:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/metrics
                    interval: 60000
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.meter_provider.unwrap();
    assert_eq!(provider.readers.len(), 1);
}

#[test]
fn parse_logger_provider() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            logger_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/logs
        "},
        &Default::default(),
    )
    .unwrap();

    let provider = config.logger_provider.unwrap();
    assert!(!provider.processors.is_empty());
}

#[test]
fn parse_resource() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            resource:
              attributes:
                - name: service.name
                  value: my-service
                - name: service.version
                  value: 1.0.0
        "},
        &Default::default(),
    )
    .unwrap();

    let resource = config.resource.unwrap();
    assert_eq!(resource.attributes.len(), 2);
}

#[test]
fn parse_propagator() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            propagator:
              composite:
                - tracecontext
                - baggage
        "},
        &Default::default(),
    )
    .unwrap();

    let propagator = config.propagator.unwrap();
    assert_eq!(propagator.composite.len(), 2);
}

#[test]
fn parse_full_config() {
    let config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            file_format: '1.0-rc.1'
            disabled: false
            log_level: info

            attribute_limits:
              attribute_count_limit: 128
              attribute_value_length_limit: 1024

            resource:
              attributes:
                - name: service.name
                  value: my-service

            propagator:
              composite:
                - tracecontext
                - baggage

            tracer_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/traces
              sampler: always_on
              limits:
                attribute_count_limit: 128

            meter_provider:
              readers:
                - periodic:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/metrics

            logger_provider:
              processors:
                - batch:
                    exporter:
                      otlp_http:
                        endpoint: http://localhost:4318/v1/logs
        "},
        &Default::default(),
    )
    .unwrap();

    assert_eq!(config.file_format, Some("1.0-rc.1".to_string()));
    assert_eq!(config.disabled, Some(false));
    assert!(config.log_level.is_some());
    assert!(config.attribute_limits.is_some());
    assert!(config.resource.is_some());
    assert!(config.propagator.is_some());
    assert!(config.tracer_provider.is_some());
    assert!(config.meter_provider.is_some());
    assert!(config.logger_provider.is_some());
}

#[test]
fn test_json_schema() {
    insta::assert_json_snapshot!(apollo_configuration::export_json_schema::<
        OpenTelemetryConfig,
    >());
}
