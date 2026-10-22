//! Validate implementation for fixed-size arrays.

use crate::ErrorCollector;
use crate::Validate;

impl<T: Validate, const N: usize> Validate for [T; N] {
    fn validate(&self, errors: ErrorCollector<'_>) {
        self.as_slice().validate(errors);
    }
}
