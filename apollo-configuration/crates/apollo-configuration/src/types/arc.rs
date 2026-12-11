//! Validate implementation for `Arc<T>`.

use std::sync::Arc;

use crate::ErrorCollector;
use crate::Validate;

impl<T: ?Sized + Validate> Validate for Arc<T> {
    fn validate(&self, errors: ErrorCollector<'_>) {
        (**self).validate(errors);
    }
}
