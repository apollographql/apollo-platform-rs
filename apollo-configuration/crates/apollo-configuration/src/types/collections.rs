//! Validate implementations for standard collections.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{BuildHasher, Hash};

use crate::ErrorCollector;
use crate::Validate;

impl<T: Validate> Validate for Vec<T> {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (index, element) in self.iter().enumerate() {
            element.validate(errors.nest(index));
        }
    }
}

impl<T: Validate> Validate for VecDeque<T> {
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (index, element) in self.iter().enumerate() {
            element.validate(errors.nest(index));
        }
    }
}

impl<K, V, S> Validate for HashMap<K, V, S>
where
    K: Eq + Hash + AsRef<str> + Validate,
    V: Validate,
    S: BuildHasher,
{
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (key, value) in self {
            // Keys have no path of their own, so they are validated at the map's location.
            key.validate(errors.inner());
            value.validate(errors.nest(key.as_ref()));
        }
    }
}

impl<K, V> Validate for BTreeMap<K, V>
where
    K: Ord + AsRef<str> + Validate,
    V: Validate,
{
    fn validate(&self, mut errors: ErrorCollector<'_>) {
        for (key, value) in self {
            key.validate(errors.inner());
            value.validate(errors.nest(key.as_ref()));
        }
    }
}
