//! Tests for HTML format output (to_html)

mod common;

use apollo_errors::Error as ErrorTrait;
use common::{ErrorWithFields, ErrorWithHelp, PrefixedError, SimpleError};
use insta::assert_snapshot;

#[test]
fn test_simple_error_html() {
    let error = SimpleError::Simple;
    let html = error.to_html();
    assert_snapshot!(html, @r#"
    <div class="error">
    <h3 class="error-code">TEST_SIMPLE</h3>
    <p class="error-message">Something went wrong</p>

    </div>
    "#);
}

#[test]
fn test_error_with_help_html() {
    let error = ErrorWithHelp::ConfigError;
    let html = error.to_html();
    assert_snapshot!(html, @r#"
    <div class="error">
    <h3 class="error-code">CONFIG_ERROR</h3>
    <p class="error-message">Configuration error</p>
    <p class="error-help">Check your configuration file</p>
    </div>
    "#);
}

#[test]
fn test_error_with_single_extension_field_html() {
    let error = ErrorWithFields::MissingConfig {
        expected_path: "/etc/app/config.yaml".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">CONFIG_MISSING</h3>
    <p class="error-message">Missing configuration</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">expectedPath:</span> <span class="field-value">/etc/app/config.yaml</span></div>
    </div>
    </div>
    "###);
}

#[test]
fn test_error_with_multiple_extension_fields_html() {
    let error = ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: "/etc/server.conf".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">CONFIG_INVALID_PORT</h3>
    <p class="error-message">Invalid port</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">port:</span> <span class="field-value">8080</span></div>
    <div class="error-field"><span class="field-name">configFile:</span> <span class="field-value">/etc/server.conf</span></div>
    </div>
    </div>
    "###);
}

#[test]
fn test_prefixed_error_with_extensions_html() {
    let error = PrefixedError::ValidationFailed;
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">APOLLO_GRAPH_VALIDATION_FAILED</h3>
    <p class="error-message">Graph validation failed</p>

    </div>
    "###);
}

#[test]
fn test_error_with_numeric_extension_html() {
    let error = ErrorWithFields::InvalidPort {
        port: 65535,
        config_file: "/app/settings.toml".to_string(),
    };
    let html = error.to_html();
    assert_snapshot!(html, @r###"
    <div class="error">
    <h3 class="error-code">CONFIG_INVALID_PORT</h3>
    <p class="error-message">Invalid port</p>

    <div class="error-extensions">
    <div class="error-field"><span class="field-name">port:</span> <span class="field-value">65535</span></div>
    <div class="error-field"><span class="field-name">configFile:</span> <span class="field-value">/app/settings.toml</span></div>
    </div>
    </div>
    "###);
}
