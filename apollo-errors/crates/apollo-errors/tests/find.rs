//! Tests for borrowing one error by type out of the chain it arrived in

mod common;

use apollo_errors::find_in;
use common::ErrorWithHeaders;
use common::RateLimitStructError;
use miette::Diagnostic;
use std::error::Error;
use std::sync::Arc;

type BoxError = Box<dyn Error + Send + Sync>;
type BoxDiagnostic = Box<dyn Diagnostic + Send + Sync>;

/// A wrapper carrying the error it was raised from as its source, as a service reporting a
/// failed call does.
#[derive(Debug)]
struct CallFailed(BoxError);

impl std::fmt::Display for CallFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the call failed: {}", self.0)
    }
}

impl Error for CallFailed {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&*self.0)
    }
}

fn rate_limited() -> RateLimitStructError {
    RateLimitStructError {
        retry_after: 30,
        limit: 100,
    }
}

/// What a caller acting on a rejection reads off it, borrowed back out of whatever it arrived in.
fn retry_after_in(error: &BoxError) -> Option<u64> {
    find_in::<RateLimitStructError>(&**error).map(|limited| limited.retry_after)
}

#[test]
fn the_error_itself_is_found() {
    let rejection: BoxError = Box::new(rate_limited());

    assert_eq!(retry_after_in(&rejection), Some(30));
}

#[test]
fn an_error_carried_as_a_source_is_found() {
    let rejection: BoxError = Box::new(CallFailed(Box::new(CallFailed(Box::new(rate_limited())))));

    assert_eq!(retry_after_in(&rejection), Some(30));
}

#[test]
fn another_error_of_the_same_shape_is_not_a_match() {
    // Both report a caller that asked too often, so only the type tells them apart.
    let rejection: BoxError = Box::new(ErrorWithHeaders::RateLimitExceeded {
        retry_after: 30,
        remaining: 0,
    });

    assert_eq!(retry_after_in(&rejection), None);
    assert!(find_in::<ErrorWithHeaders>(&*rejection).is_some());
}

#[test]
fn an_unrelated_error_is_not_a_match() {
    let failure: BoxError = "the host is unreachable".into();

    assert_eq!(retry_after_in(&failure), None);
}

#[test]
fn an_error_shared_as_an_arc_is_found() {
    let shared: Arc<dyn Error + Send + Sync> = Arc::new(rate_limited());
    let rejection: BoxError = Box::new(CallFailed(Box::new(shared)));

    assert_eq!(retry_after_in(&rejection), Some(30));
}

#[test]
fn an_error_shared_as_an_arc_of_its_own_type_is_found() {
    let rejection: BoxError = Box::new(CallFailed(Box::new(Arc::new(rate_limited()))));

    assert_eq!(retry_after_in(&rejection), Some(30));
}

/// A wrapper carrying a boxed diagnostic as its source, as the crates that collect diagnostics
/// into `Box<dyn Diagnostic>` hand them on.
#[derive(Debug)]
struct Collected(BoxDiagnostic);

impl std::fmt::Display for Collected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "a rule was broken: {}", self.0)
    }
}

impl Error for Collected {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.0)
    }
}

#[test]
fn an_error_boxed_as_a_diagnostic_is_found() {
    let rejection: BoxError = Box::new(Collected(Box::new(rate_limited())));

    assert_eq!(retry_after_in(&rejection), Some(30));
}

#[test]
fn an_error_shared_as_an_arc_without_send_or_sync_is_found() {
    #[derive(Debug)]
    struct Shared(Arc<dyn Error>);

    impl std::fmt::Display for Shared {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "the call failed: {}", self.0)
        }
    }

    impl Error for Shared {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(&self.0)
        }
    }

    let rejection = Shared(Arc::new(rate_limited()));

    assert_eq!(
        find_in::<RateLimitStructError>(&rejection).map(|limited| limited.retry_after),
        Some(30)
    );
}

#[test]
fn an_error_shared_as_an_arc_of_a_diagnostic_is_found() {
    #[derive(Debug)]
    struct Collected(Arc<dyn Diagnostic + Send + Sync>);

    impl std::fmt::Display for Collected {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            write!(f, "a rule was broken: {}", self.0)
        }
    }

    impl Error for Collected {
        fn source(&self) -> Option<&(dyn Error + 'static)> {
            Some(&self.0)
        }
    }

    let rejection: BoxError = Box::new(Collected(Arc::new(rate_limited())));

    assert_eq!(retry_after_in(&rejection), Some(30));
}

#[test]
fn an_error_held_in_a_box_of_its_own_type_is_found() {
    let rejection: BoxError = Box::new(CallFailed(Box::new(Box::new(rate_limited()))));

    assert_eq!(retry_after_in(&rejection), Some(30));
}
