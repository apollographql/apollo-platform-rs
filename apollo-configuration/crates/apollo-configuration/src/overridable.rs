use crate::Configuration;
use crate::Validate;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Default, JsonSchema, Serialize, Deserialize)]
#[schemars(rename = "Overridable{T}")]
pub struct Overridable<T> {
    pub global: T,
    pub overrides: HashMap<String, T>,
}

impl<T: Validate> Validate for Overridable<T> {
    fn validate(&mut self, errors: &mut Vec<crate::ValidationError>) {
        self.global.validate(errors);
        for value in self.overrides.values_mut() {
            value.validate(errors);
        }
    }
}

impl<T: Configuration> Configuration for Overridable<T> {}

impl<T> Overridable<T> {
    pub fn resolve<'a>(&'a self, key: &str) -> &'a T {
        self.overrides.get(key).unwrap_or(&self.global)
    }
}
