use crate::RedactionStrategy;
use std::fmt;

/// Redact all but the first N characters.
///
/// Shows the first N characters, then redacts the rest with asterisks.
/// The number of asterisks reflects the number of redacted characters.
///
/// If the value has N or fewer characters, no redaction occurs.
///
/// This is a configurable version - for common cases, prefer [`First4Redactor`](super::First4Redactor).
///
/// ```rust
/// use apollo_redaction::Redacted;
/// use apollo_redaction::strategy::FixedRedactor;
///
/// fn fixed<const N: usize>(input: &str) -> String {
///     Redacted::<_, FixedRedactor<N>>::new(input).to_string()
/// }
///
/// assert_eq!(fixed::<4>("password123"), "pass*******");
/// assert_eq!(fixed::<2>("test"), "te**");
/// assert_eq!(fixed::<4>("abc"), "abc"); // no redaction if <= N chars
/// ```
#[derive(Clone)]
pub struct FixedRedactor<const N: usize>;

impl<const N: usize> Default for FixedRedactor<N> {
    fn default() -> Self {
        Self
    }
}

impl<T: AsRef<str>, const N: usize> RedactionStrategy<T> for FixedRedactor<N> {
    fn display(&self, value: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = value.as_ref();
        let len = s.chars().count();

        if len <= N {
            write!(f, "{s}")
        } else {
            for c in s.chars().take(N) {
                write!(f, "{c}")?;
            }
            for _ in N..len {
                write!(f, "*")?;
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Redacted;

    fn fixed<const N: usize>(input: &str) -> String {
        Redacted::<_, FixedRedactor<N>>::new(input).to_string()
    }

    #[test]
    fn test_fixed_4() {
        assert_eq!(fixed::<4>("password123"), "pass*******");
        assert_eq!(fixed::<4>("test"), "test");
    }

    #[test]
    fn test_fixed_2() {
        assert_eq!(fixed::<2>("test"), "te**");
    }

    #[test]
    fn test_short_input() {
        assert_eq!(fixed::<4>("abc"), "abc");
        assert_eq!(fixed::<4>("ab"), "ab");
        assert_eq!(fixed::<4>(""), "");
    }

    #[test]
    fn test_fixed_0() {
        assert_eq!(fixed::<0>("test"), "****");
        assert_eq!(fixed::<0>(""), "");
    }

    #[test]
    fn test_unicode() {
        assert_eq!(fixed::<4>("안녕하세요한글"), "안녕하세***");
    }
}
