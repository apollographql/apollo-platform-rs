//! Reading the registered diagnostic code of a type-erased error.

mod common;

use apollo_errors::diagnostic_code;
use common::{ErrorWithFields, InnerError, SimpleStructError, TransparentWrapperError};
use std::error::Error;
use std::sync::Arc;

type BoxError = Box<dyn Error + Send + Sync>;

#[test]
fn a_boxed_error_reports_the_code_of_its_variant() {
    let error: BoxError = Box::new(ErrorWithFields::InvalidPort {
        port: 8080,
        config_file: String::new(),
    });
    assert_eq!(
        diagnostic_code(error.as_ref()),
        Some("config::invalid_port")
    );

    let error: BoxError = Box::new(SimpleStructError);
    assert_eq!(diagnostic_code(error.as_ref()), Some("structs::simple"));
}

#[test]
fn a_transparent_variant_reports_the_code_it_forwards_to() {
    let error: BoxError = Box::new(TransparentWrapperError::Inner(InnerError::DatabaseError));
    assert_eq!(
        diagnostic_code(error.as_ref()),
        Some("db::connection_failed")
    );
}

#[test]
fn an_error_shared_through_an_arc_reports_its_code() {
    let shared: Arc<dyn Error + Send + Sync> =
        Arc::new(InnerError::NetworkTimeout { timeout_ms: 1 });
    let error: BoxError = Box::new(shared);
    assert_eq!(diagnostic_code(error.as_ref()), Some("network::timeout"));
}

#[test]
fn any_other_error_has_no_code() {
    let error: BoxError = "a plain message".into();
    assert_eq!(diagnostic_code(error.as_ref()), None);
}
