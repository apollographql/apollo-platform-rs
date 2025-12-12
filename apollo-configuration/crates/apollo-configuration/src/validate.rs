use crate::errors::ValidationError;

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
    fn validate(&mut self, _errors: &mut Vec<ValidationError>) {}
}

/// Implement a wildcard `Validate` for a list of types, accepting any input as valid.
macro_rules! wildcard_validate {
    ( $( $ty:ty ),+ ) => {
        $(
            impl Validate for $ty {
                fn validate(&mut self, _errors: &mut Vec<ValidationError>) {}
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
    fn validate(&mut self, errors: &mut Vec<ValidationError>) {
        if let Some(inner) = self {
            inner.validate(errors);
        }
    }
}

impl<T: Validate> Validate for Box<T> {
    fn validate(&mut self, errors: &mut Vec<ValidationError>) {
        (**self).validate(errors);
    }
}

impl<T: Validate> Validate for Vec<T> {
    fn validate(&mut self, errors: &mut Vec<ValidationError>) {
        for element in self {
            element.validate(errors);
        }
    }
}

#[cfg(feature = "url2")]
impl Validate for url2::Url {}

