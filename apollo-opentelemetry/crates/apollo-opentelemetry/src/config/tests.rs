
#[test]
fn rate_limited_span_processor_auto_computes_concurrent_exports() {
    // When only max_rate is set, max_concurrent_exports is computed to achieve it.
    // max_rate=500 with default schedule_delay=5000ms, batch_size=512:
    // throughput_per_export = 512 * 1000 / 5000 = 102.4/s
    // concurrent_exports = ceil(500 / 102.4) = 5
    let _config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
        "},
        &Default::default(),
    )
    .unwrap();
}

#[test]
fn rate_limited_span_processor_invalid_all_params_set_insufficient() {
    // When user explicitly sets all params but they can't achieve the rate, validation fails.
    // max_rate=500, schedule_delay=5000ms, batch_size=100, concurrent=1 = 20/s throughput
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 100
                    max_concurrent_exports: 1
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("batch processor throughput") && err.contains("is less than max_rate"),
        "unexpected error: {err}"
    );
    // schedule_delay not set, so it should be suggested
    assert!(
        err.contains("decrease schedule_delay"),
        "should suggest unset schedule_delay: {err}"
    );
    // batch_size and concurrent_exports are set, so they should NOT be suggested
    assert!(
        !err.contains("increase max_export_batch_size")
            && !err.contains("increase max_concurrent_exports"),
        "should not suggest explicitly set parameters: {err}"
    );
}

#[test]
fn rate_limited_span_processor_invalid_explicit_concurrent_exports_too_low() {
    // When user explicitly sets concurrent_exports too low, validation fails.
    // Suggests increasing batch_size or decreasing schedule_delay (unset params)
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_concurrent_exports: 1
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("batch processor throughput") && err.contains("is less than max_rate"),
        "unexpected error: {err}"
    );
    // concurrent_exports is set, so should NOT suggest it
    assert!(
        !err.contains("increase max_concurrent_exports"),
        "should not suggest explicitly set max_concurrent_exports: {err}"
    );
    // batch_size and schedule_delay are not set, so should suggest them
    assert!(
        err.contains("increase max_export_batch_size") && err.contains("decrease schedule_delay"),
        "should suggest unset parameters: {err}"
    );
}

#[test]
fn rate_limited_span_processor_valid_with_explicit_batch_size() {
    // User can explicitly set batch_size, concurrent_exports is auto-computed
    // batch_size=2500 / 5000ms * concurrent = 500/s needs concurrent = 1
    let _config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_export_batch_size: 2500
        "},
        &Default::default(),
    )
    .unwrap();
}

#[test]
fn rate_limited_span_processor_valid_with_explicit_concurrent_exports() {
    // User can explicitly set concurrent_exports if it's sufficient
    // batch_size=512 / 5000ms * 5 = 512/s throughput >= 500/s
    let _config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_concurrent_exports: 5
        "},
        &Default::default(),
    )
    .unwrap();
}

#[test]
fn rate_limited_log_processor_auto_computes_concurrent_exports() {
    // When only max_rate is set, concurrent_exports is computed to achieve it.
    let _config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
        "},
        &Default::default(),
    )
    .unwrap();
}

#[test]
fn rate_limited_log_processor_invalid_explicit_concurrent_exports_too_low() {
    // When user explicitly sets concurrent_exports too low, validation fails.
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 500
                    max_concurrent_exports: 1
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("batch processor throughput") && err.contains("is less than max_rate"),
        "unexpected error: {err}"
    );
}

#[test]
fn rate_limited_span_processor_rejects_excessive_concurrent_exports() {
    // max_rate=10000 with defaults (batch_size=512, schedule_delay=5000) would need:
    // concurrent = ceil(10000 * 5000 / (512 * 1000)) = ceil(97.6) = 98
    // This exceeds the limit of 16, so validation should fail.
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("concurrent exports") && err.contains("exceeding the limit"),
        "unexpected error: {err}"
    );
    // Should suggest decreasing max_rate
    assert!(
        err.contains("decrease max_rate"),
        "should suggest decreasing max_rate: {err}"
    );
}

#[test]
fn rate_limited_span_processor_allows_explicit_high_concurrent_exports() {
    // User can explicitly set high concurrent_exports if they know what they're doing.
    // max_rate=10000 with concurrent_exports=100, batch_size=512, schedule_delay=5000
    // throughput = (1000/5000) * 512 * 100 = 10240/s >= 10000/s
    let _config: OpenTelemetryConfig = parse_yaml(
        indoc::indoc! {"
            tracer_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
                    max_concurrent_exports: 100
        "},
        &Default::default(),
    )
    .unwrap();
}

#[test]
fn rate_limited_log_processor_rejects_excessive_concurrent_exports() {
    // Same test for logs
    let result: Result<OpenTelemetryConfig, _> = parse_yaml(
        indoc::indoc! {"
            logger_provider:
              processors:
                - rate_limited:
                    exporter:
                      console: {}
                    max_rate: 10000
        "},
        &Default::default(),
    );

    assert!(result.is_err());
    let err = format!("{:?}", result.unwrap_err());
    assert!(
        err.contains("concurrent exports") && err.contains("exceeding the limit"),
        "unexpected error: {err}"
    );
}
