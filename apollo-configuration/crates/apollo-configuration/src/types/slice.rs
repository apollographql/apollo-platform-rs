//! Validate implementation for slices.

use crate::ErrorCollector;
use crate::Validate;

impl<T: Validate> Validate for [T] {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (index, element) in self.iter().enumerate() {
            element.validate(errors.nest(index));
        }
    }
}
