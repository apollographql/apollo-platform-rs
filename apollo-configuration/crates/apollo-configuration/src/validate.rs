use crate::ValidationErrors;
use crate::YamlLocationData;
use crate::errors::ValidationError;
use jsonschema::paths::Location;
use jsonschema::paths::LocationSegment;
use std::fmt::Display;
use std::marker::PhantomData;

/// The `T` type parameter is meaningless, and only exists to prevent misuse like forgetting to
/// call `.nest()` when calling a nested validator.
/// XXX(@goto-bus-stop): This might not be worth the ergonomic hit.
pub struct Validator<'e, T: ?Sized> {
    location_data: &'e YamlLocationData,
    errors: &'e mut Vec<ValidationError>,
    path: Location,
    _data: PhantomData<T>,
}

impl<'e, T> Validator<'e, T> {
    pub(crate) fn new(
        location_data: &'e YamlLocationData,
        errors: &'e mut Vec<ValidationError>,
    ) -> Self {
        Self {
            location_data,
            errors,
            path: Location::new(),
            _data: PhantomData,
        }
    }

    /// Produce a validator for an "inner" type. This means a type that's nested in Rust-land, but
    /// not in the source YAML.
    ///
    /// For example, the [`Validate`] implementation for `Option<T>` use `.inner()` to produce a
    /// validator for `T`.
    pub fn inner<'s, S>(&'s mut self) -> Validator<'s, S> {
        Validator {
            location_data: self.location_data,
            errors: self.errors,
            path: self.path.clone(),
            _data: PhantomData,
        }
    }

    /// Produce a validator for a nested segment.
    pub fn nest<'s, 'a, S>(
        &'s mut self,
        segment: impl Into<LocationSegment<'a>>,
    ) -> Validator<'s, S> {
        Validator {
            location_data: self.location_data,
            errors: self.errors,
            path: self.path.join(segment),
            _data: PhantomData,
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
/// Most of the time, you will not use the `Validate` trait directly, but instead use
/// `#[config(validate)]` attributes. You will need to implement the `Validate` trait for custom
/// types in order to use them in configuration.
pub trait Validate {
    /// The default implementation of `validate` accepts all inputs.
    fn validate<'a>(&mut self, _errors: Validator<'a, Self>) {}
}

/// Implement a wildcard `Validate` for a list of types, accepting any input as valid.
macro_rules! wildcard_validate {
    ( $( $ty:ty ),+ ) => {
        $(
            impl Validate for $ty {
                fn validate(&mut self, _errors: Validator<'_, $ty>) {}
            }
        )+
    }
}

wildcard_validate!(
    bool,
    i8,
    u8,
    i16,
    u16,
    i32,
    u32,
    i64,
    u64,
    isize,
    usize,
    std::num::NonZeroI8,
    std::num::NonZeroU8,
    std::num::NonZeroI16,
    std::num::NonZeroU16,
    std::num::NonZeroI32,
    std::num::NonZeroU32,
    std::num::NonZeroI64,
    std::num::NonZeroU64,
    std::num::NonZeroIsize,
    std::num::NonZeroUsize,
    str,
    String,
    ()
);

impl<T: Validate> Validate for Option<T> {
    fn validate(&mut self, mut errors: Validator<'_, Self>) {
        if let Some(inner) = self {
            inner.validate(errors.inner());
        }
    }
}

impl<T: Validate> Validate for Box<T> {
    fn validate(&mut self, mut errors: Validator<'_, Self>) {
        (**self).validate(errors.inner());
    }
}

impl<T: Validate> Validate for Vec<T> {
    fn validate(&mut self, mut errors: Validator<'_, Self>) {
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
            fn validate(&mut self, mut errors: Validator<'_, Self>) {
                errors.nest::<usize>("a").report("always wrong");
                errors.nest::<usize>("b").report("never correct");
            }
        }

        let err = validate(Config { a: 0, b: 1 }).expect_err("should return errors");
        assert_eq!(err.errors.len(), 2);
    }
}
