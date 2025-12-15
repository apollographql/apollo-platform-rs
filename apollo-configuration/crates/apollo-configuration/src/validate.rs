//! Implementation for custom validation rules in configuration.

use crate::ValidationErrors;
use crate::YamlLocationData;
use crate::errors::ValidationError;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use std::fmt::Display;

pub struct Validator<'e> {
    location_data: &'e YamlLocationData,
    errors: &'e mut Vec<ValidationError>,
    path: Location,
}

impl<'e> Validator<'e> {
    pub(crate) fn new(
        location_data: &'e YamlLocationData,
        errors: &'e mut Vec<ValidationError>,
    ) -> Self {
        Self {
            location_data,
            errors,
            path: Location::new(),
        }
    }

    /// Produce a validator for an "inner" type. This means a type that's nested in Rust-land, but
    /// not in the source YAML.
    ///
    /// For example, the [`Validate`] implementation for `Option<T>` use `.inner()` to produce a
    /// validator for `T`.
    pub fn inner(&mut self) -> Validator<'_> {
        Validator {
            location_data: self.location_data,
            errors: self.errors,
            path: self.path.clone(),
        }
    }

    /// Produce a validator for a nested segment.
    pub fn nest<'s, 'a>(&'s mut self, segment: impl Into<LocationSegment<'a>>) -> Validator<'s> {
        Validator {
            location_data: self.location_data,
            errors: self.errors,
            path: self.path.join(segment),
        }
    }

    /// Report a validation error at the current location.
    /// XXX(@goto-bus-stop): Ideally we would integrate this with `apollo-errors`, i think, so that
    /// you can produce rich diagnostics with custom error codes and help text etc
    pub fn report(&mut self, message: impl Display) {
        self.errors.push(ValidationError {
            label: self
                .location_data
                .resolve_instance_span(&self.path)
                .unwrap_or(miette::SourceSpan::new(0.into(), 0)),
            message: message.to_string(),
        });
    }
}

/// Validation trait for configuration values.
///
/// Configuration is primarily validated with JSON Schema. But not all invalid configurations can
/// be prevented that way -- for example, encoding a constraint across different members of an
/// object can be difficult or impossible. The `Validate` trait supports running additional
/// validations on top of JSON Schema.
///
/// Most of the time, you should not use the `Validate` trait directly, but instead use
/// `#[config(validate)]` attributes. You can implement the `Validate` trait to use a custom type
/// as a configuration value.
pub trait Validate {
    /// The default implementation of `validate` accepts all inputs.
    fn validate<'a>(&mut self, _errors: Validator<'a>) {}
}

// Implement a wildcard `Validate` for a bunch of types, accepting any input as valid.
impl Validate for bool {}
impl Validate for i8 {}
impl Validate for u8 {}
impl Validate for i16 {}
impl Validate for u16 {}
impl Validate for i32 {}
impl Validate for u32 {}
impl Validate for i64 {}
impl Validate for u64 {}
impl Validate for isize {}
impl Validate for usize {}
impl Validate for std::num::NonZeroI8 {}
impl Validate for std::num::NonZeroU8 {}
impl Validate for std::num::NonZeroI16 {}
impl Validate for std::num::NonZeroU16 {}
impl Validate for std::num::NonZeroI32 {}
impl Validate for std::num::NonZeroU32 {}
impl Validate for std::num::NonZeroI64 {}
impl Validate for std::num::NonZeroU64 {}
impl Validate for std::num::NonZeroIsize {}
impl Validate for std::num::NonZeroUsize {}
impl Validate for str {}
impl Validate for String {}
impl Validate for () {}

impl<T: Validate> Validate for Option<T> {
    fn validate(&mut self, mut errors: Validator<'_>) {
        if let Some(inner) = self {
            inner.validate(errors.inner());
        }
    }
}

impl<T: Validate> Validate for Box<T> {
    fn validate(&mut self, mut errors: Validator<'_>) {
        (**self).validate(errors.inner());
    }
}

impl<T: Validate> Validate for Vec<T> {
    fn validate(&mut self, mut errors: Validator<'_>) {
        for (index, element) in self.iter_mut().enumerate() {
            element.validate(errors.nest(index));
        }
    }
}

#[cfg(feature = "url2")]
impl Validate for url2::Url {}

/// Validate a programmatically created value.
///
/// This is intended for use in testing custom validation rules, so you can
/// create a Rust value and just run the validator.
///
/// In the real world, configurations should be deserialized with [`crate::parse_yaml`], and
/// validation will be done by the apollo-configuration crate.
///
/// We also recommend using YAML configurations in tests as much as possible, to make sure
/// that you're testing configurations that your users can actually write.
pub fn validate<T: Validate>(mut value: T) -> Result<T, ValidationErrors> {
    let location_data = YamlLocationData::empty();

    let mut errors = vec![];
    value.validate(Validator::new(&location_data, &mut errors));

    if errors.is_empty() {
        Ok(value)
    } else {
        Err(ValidationErrors {
            source_code: None,
            errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Validate;
    use super::Validator;
    use super::validate;

    #[test]
    fn programmatic_validation() {
        validate("".to_string()).expect("should pass for a simple value");
        validate(0).expect("should pass for a primitive value");

        #[derive(Debug)]
        struct Config {
            #[expect(unused)]
            a: usize,
            #[expect(unused)]
            b: usize,
        }
        impl Validate for Config {
            fn validate(&mut self, mut errors: Validator<'_>) {
                errors.nest("a").report("always wrong");
                errors.nest("b").report("never correct");
            }
        }

        let err = validate(Config { a: 0, b: 1 }).expect_err("should return errors");
        assert_eq!(err.errors.len(), 2);
    }
}
