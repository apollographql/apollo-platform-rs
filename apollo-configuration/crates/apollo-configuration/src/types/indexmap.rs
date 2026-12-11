//! Validate implementation for `indexmap::IndexSet`.

use std::hash::{BuildHasher, Hash};

use indexmap::IndexSet;

use crate::ErrorCollector;
use crate::Validate;

impl<T: Eq + Hash + Validate, S: BuildHasher> Validate for IndexSet<T, S> {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (index, element) in self.iter().enumerate() {
            element.validate(errors.nest(index));
        }
    }
}
