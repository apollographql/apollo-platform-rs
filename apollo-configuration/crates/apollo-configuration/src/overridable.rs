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
    fn validate<'a>(&mut self, mut errors: crate::validate::Validator<'a, Self>) {
        self.global.validate(errors.nest("global"));
        let mut errors = errors.nest::<()>("overrides");
        for (index, value) in self.overrides.values_mut().enumerate() {
            value.validate(errors.nest(index));
        }
    }
}

impl<T: Configuration> Configuration for Overridable<T> {}

impl<T> Overridable<T> {
    pub fn resolve<'a>(&'a self, key: &str) -> &'a T {
        self.overrides.get(key).unwrap_or(&self.global)
    }
}
