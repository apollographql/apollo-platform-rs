//! Validate implementation for `Box<T>`.

use crate::ErrorCollector;
use crate::Validate;

impl<T: Validate> Validate for Box<T> {
    fn validate(&self, errors: ErrorCollector<'_>) {
        (**self).validate(errors);
    }
}
