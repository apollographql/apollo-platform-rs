//! Tests for miette-specific attributes

mod common;

use apollo_errors::Error;
use insta::assert_snapshot;
use miette::{Diagnostic, GraphicalReportHandler, GraphicalTheme, Severity, SourceSpan};

/// Simple error for use as diagnostic source
#[derive(Error)]
pub enum InnerError {
    #[error("Inner error occurred")]
    #[diagnostic(code(inner::error))]
    Inner,
}

/// Error with redaction in Display
#[derive(Error)]
pub enum ErrorWithRedactedDisplay {
    #[error("Authentication failed for user {username} with password {password}")]
    #[diagnostic(code(auth::failed))]
    AuthFailed {
        username: String,

        #[redact(password)]
        password: String,
    },

    #[error("Payment declined for card {card_number}")]
    #[diagnostic(code(payment::declined))]
    PaymentDeclined {
        #[redact(card)]
        card_number: String,
    },
}

/// Error with source
#[derive(Error)]
pub enum ErrorWithSource {
    #[error("Outer error wrapping inner")]
    #[diagnostic(code(outer::error))]
    Outer {
        #[source]
        inner: InnerError,
    },
}

/// Error with source code and labels
#[derive(Error)]
pub enum ErrorWithSourceCode {
    #[error("Parse error at position")]
    #[diagnostic(code(parse::error))]
    ParseError {
        #[source_code]
        src: String,

        #[label("error occurs here")]
        span: SourceSpan,
    },

    #[error("Multiple issues found")]
    #[diagnostic(code(parse::multiple))]
    MultipleLabels {
        #[source_code]
        src: String,

        #[label("first issue")]
        first: SourceSpan,

        #[label("second issue")]
        second: SourceSpan,
    },
}

/// Error with help text
#[derive(Error)]
pub enum ErrorWithHelp {
    #[error("Configuration error")]
    #[diagnostic(code(config::error), help("Check your config file for typos"))]
    ConfigError,

    #[error("No help available")]
    #[diagnostic(code(no::help))]
    NoHelp,
}

/// Error with URL
#[derive(Error)]
pub enum ErrorWithUrl {
    #[error("API error")]
    #[diagnostic(code(api::error), url("https://docs.example.com/errors/api"))]
    ApiError,

    #[error("No URL available")]
    #[diagnostic(code(no::url))]
    NoUrl,
}

/// Error with severity
#[derive(Error)]
pub enum ErrorWithSeverity {
    #[error("Critical failure")]
    #[diagnostic(code(critical::error), severity(Error))]
    Critical,

    #[error("Warning condition")]
    #[diagnostic(code(warning::condition), severity(Warning))]
    Warning,

    #[error("Advice for improvement")]
    #[diagnostic(code(advice::tip), severity(Advice))]
    Advice,

    #[error("Default severity")]
    #[diagnostic(code(default::severity))]
    Default,
}

/// Error with related diagnostics
#[derive(Error)]
pub enum ErrorWithRelatedDiagnostics {
    #[error("Multiple errors occurred")]
    #[diagnostic(code(multi::error))]
    MultipleErrors {
        #[related]
        errors: Vec<InnerError>,
    },

    #[error("No related errors")]
    #[diagnostic(code(single::error))]
    SingleError,
}

#[test]
fn test_source() {
    let error = ErrorWithSource::Outer {
        inner: InnerError::Inner,
    };

    // Test miette::Diagnostic::diagnostic_source()
    let diag_source = error.diagnostic_source();
    assert!(
        diag_source.is_some(),
        "diagnostic_source() should return Some"
    );

    let diag_source = diag_source.unwrap();
    let code = diag_source.code().map(|c| c.to_string());
    assert_eq!(code, Some("INNER_ERROR".to_string()));

    // Test that #[source] ALSO implements std::error::Error::source()
    let std_source = std::error::Error::source(&error);
    assert!(
        std_source.is_some(),
        "Error::source() should also return Some with #[source]"
    );

    // Verify it's the same inner error
    let std_source_str = std_source.unwrap().to_string();
    assert_eq!(std_source_str, "Inner error occurred");
}

#[test]
fn test_no_source_means_no_std_source() {
    // Error without #[source] should return None for both
    let error = InnerError::Inner;

    let diag_source = error.diagnostic_source();
    assert!(
        diag_source.is_none(),
        "diagnostic_source() should return None"
    );

    let std_source = std::error::Error::source(&error);
    assert!(
        std_source.is_none(),
        "Error::source() should return None when no #[source] field"
    );
}

#[test]
fn test_source_code() {
    let error = ErrorWithSourceCode::ParseError {
        src: "let x = ;".to_string(),
        span: SourceSpan::from(8..9),
    };

    let source_code = error.source_code();
    assert!(source_code.is_some(), "source_code() should return Some");
}

#[test]
fn test_labels_single() {
    let error = ErrorWithSourceCode::ParseError {
        src: "let x = ;".to_string(),
        span: SourceSpan::from(8..9),
    };

    let labels = error.labels();
    assert!(labels.is_some(), "labels() should return Some");

    let labels: Vec<_> = labels.unwrap().collect();
    assert_eq!(labels.len(), 1, "Should have 1 label");
    assert_eq!(labels[0].label(), Some("error occurs here"));
}

#[test]
fn test_labels_multiple() {
    let error = ErrorWithSourceCode::MultipleLabels {
        src: "let x = ; let y = ;".to_string(),
        first: SourceSpan::from(8..9),
        second: SourceSpan::from(18..19),
    };

    let labels = error.labels();
    assert!(labels.is_some(), "labels() should return Some");

    let labels: Vec<_> = labels.unwrap().collect();
    assert_eq!(labels.len(), 2, "Should have 2 labels");
    assert_eq!(labels[0].label(), Some("first issue"));
    assert_eq!(labels[1].label(), Some("second issue"));
}

#[test]
fn test_no_source_code() {
    // Use an error without source_code
    let error = InnerError::Inner;
    let source = error.source_code();
    assert!(source.is_none(), "source_code() should return None");
}

#[test]
fn test_no_labels() {
    // Use an error without labels
    let error = InnerError::Inner;
    let labels = error.labels();
    assert!(labels.is_none(), "labels() should return None");
}

#[test]
fn test_code() {
    let error = InnerError::Inner;
    let code = error.code();
    assert!(code.is_some(), "code() should return Some");
    assert_eq!(code.unwrap().to_string(), "INNER_ERROR");
}

#[test]
fn test_help() {
    let error = ErrorWithHelp::ConfigError;
    let help = error.help();
    assert!(help.is_some(), "help() should return Some");
    assert_eq!(
        help.unwrap().to_string(),
        "Check your config file for typos"
    );
}

#[test]
fn test_no_help() {
    let error = ErrorWithHelp::NoHelp;
    let help = error.help();
    assert!(help.is_none(), "help() should return None");
}

#[test]
fn test_url() {
    let error = ErrorWithUrl::ApiError;
    let url = error.url();
    assert!(url.is_some(), "url() should return Some");
    assert_eq!(
        url.unwrap().to_string(),
        "https://docs.example.com/errors/api"
    );
}

#[test]
fn test_no_url() {
    let error = ErrorWithUrl::NoUrl;
    let url = error.url();
    assert!(url.is_none(), "url() should return None");
}

#[test]
fn test_severity_error() {
    let error = ErrorWithSeverity::Critical;
    let severity = error.severity();
    assert!(severity.is_some(), "severity() should return Some");
    assert_eq!(severity.unwrap(), Severity::Error);
}

#[test]
fn test_severity_warning() {
    let error = ErrorWithSeverity::Warning;
    let severity = error.severity();
    assert!(severity.is_some(), "severity() should return Some");
    assert_eq!(severity.unwrap(), Severity::Warning);
}

#[test]
fn test_severity_advice() {
    let error = ErrorWithSeverity::Advice;
    let severity = error.severity();
    assert!(severity.is_some(), "severity() should return Some");
    assert_eq!(severity.unwrap(), Severity::Advice);
}

#[test]
fn test_no_severity() {
    let error = ErrorWithSeverity::Default;
    let severity = error.severity();
    assert!(
        severity.is_none(),
        "severity() should return None when not specified"
    );
}

#[test]
fn test_related() {
    let error = ErrorWithRelatedDiagnostics::MultipleErrors {
        errors: vec![InnerError::Inner, InnerError::Inner],
    };
    let related = error.related();
    assert!(related.is_some(), "related() should return Some");

    let related: Vec<_> = related.unwrap().collect();
    assert_eq!(related.len(), 2, "Should have 2 related errors");

    // Check that each related error has the expected code
    for err in related {
        let code = err.code().map(|c| c.to_string());
        assert_eq!(code, Some("INNER_ERROR".to_string()));
    }
}

#[test]
fn test_no_related() {
    let error = ErrorWithRelatedDiagnostics::SingleError;
    let related = error.related();
    assert!(related.is_none(), "related() should return None");
}

#[test]
fn test_related_empty() {
    let error = ErrorWithRelatedDiagnostics::MultipleErrors { errors: vec![] };
    let related = error.related();
    assert!(
        related.is_some(),
        "related() should return Some even for empty vec"
    );

    let related: Vec<_> = related.unwrap().collect();
    assert_eq!(related.len(), 0, "Should have 0 related errors");
}

// Helper to render a diagnostic using miette's graphical handler
fn render_diagnostic(error: &dyn Diagnostic) -> String {
    let mut output = String::new();
    let handler =
        GraphicalReportHandler::new_themed(GraphicalTheme::unicode_nocolor()).with_links(false); // Disable hyperlinks to avoid terminal escape sequences in snapshots
    handler.render_report(&mut output, error).unwrap();
    output
}

/// Error that exercises all miette features for rendering
#[derive(Error)]
pub enum ComprehensiveError {
    #[error("Failed to parse configuration file")]
    #[diagnostic(
        code(config::parse_error),
        help("Check your configuration syntax. See https://docs.example.com/config for examples."),
        url("https://docs.example.com/errors/CONFIG_PARSE_ERROR"),
        severity(Error)
    )]
    ParseError {
        #[source_code]
        src: String,

        #[label("error starts here")]
        span: SourceSpan,
    },

    #[error("Multiple syntax errors found")]
    #[diagnostic(
        code(config::multiple_errors),
        help("Fix each error individually"),
        severity(Warning)
    )]
    MultipleSyntaxErrors {
        #[source_code]
        src: String,

        #[label("missing semicolon")]
        first_error: SourceSpan,

        #[label("unexpected token")]
        second_error: SourceSpan,
    },

    #[error("Validation failed with related errors")]
    #[diagnostic(code(validation::failed), severity(Error))]
    ValidationFailed {
        #[related]
        errors: Vec<InnerError>,
    },
}

#[test]
fn test_render_parse_error() {
    let src = r"let x = 42
let y = ;
let z = 100";

    let error = ComprehensiveError::ParseError {
        src: src.to_string(),
        span: SourceSpan::from(19..20), // Points to the semicolon after empty expression
    };

    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    CONFIG_PARSE_ERROR (https://docs.example.com/errors/CONFIG_PARSE_ERROR)

      × Failed to parse configuration file
       ╭─[2:9]
     1 │ let x = 42
     2 │ let y = ;
       ·         ┬
       ·         ╰── error starts here
     3 │ let z = 100
       ╰────
      help: Check your configuration syntax. See https://docs.example.com/config for examples.
    "#);
}

#[test]
fn test_render_multiple_labels() {
    let src = "fn main() { let x = 42 let y = 10; }";

    let error = ComprehensiveError::MultipleSyntaxErrors {
        src: src.to_string(),
        first_error: SourceSpan::from(22..23), // missing semicolon after 42
        second_error: SourceSpan::from(24..27), // unexpected 'let'
    };

    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    CONFIG_MULTIPLE_ERRORS

      ⚠ Multiple syntax errors found
       ╭────
     1 │ fn main() { let x = 42 let y = 10; }
       ·                       ┬ ─┬─
       ·                       │  ╰── unexpected token
       ·                       ╰── missing semicolon
       ╰────
      help: Fix each error individually
    "#);
}

#[test]
fn test_render_with_related() {
    let error = ComprehensiveError::ValidationFailed {
        errors: vec![InnerError::Inner, InnerError::Inner],
    };

    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    VALIDATION_FAILED

      × Validation failed with related errors

    Error: INNER_ERROR

      × Inner error occurred

    Error: INNER_ERROR

      × Inner error occurred
    "#);
}

#[test]
fn test_render_help_and_url() {
    let error = ErrorWithHelp::ConfigError;
    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    CONFIG_ERROR

      × Configuration error
      help: Check your config file for typos
    "#);
}

#[test]
fn test_render_url_only() {
    let error = ErrorWithUrl::ApiError;
    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    API_ERROR (https://docs.example.com/errors/api)

      × API error
    "#);
}

#[test]
fn test_render_severity_warning() {
    let error = ErrorWithSeverity::Warning;
    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    WARNING_CONDITION

      ⚠ Warning condition
    "#);
}

#[test]
fn test_render_severity_advice() {
    let error = ErrorWithSeverity::Advice;
    let output = render_diagnostic(&error);
    assert_snapshot!(output, @r#"
    ADVICE_TIP

      ☞ Advice for improvement
    "#);
}

#[test]
fn test_display_with_field_interpolation() {
    let error = ErrorWithRedactedDisplay::AuthFailed {
        username: "alice".to_string(),
        password: "secret123".to_string(),
    };

    let display = error.to_string();
    assert_snapshot!(display, @"Authentication failed for user alice with password ********");
}

#[test]
fn test_display_with_card_redaction() {
    let error = ErrorWithRedactedDisplay::PaymentDeclined {
        card_number: "4111-1111-1111-1111".to_string(),
    };

    let display = error.to_string();
    assert_snapshot!(display, @"Payment declined for card ****-****-****-1111");
}
