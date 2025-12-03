use crate::RedactionStrategy;
use std::fmt;

/// Redact all but the first N characters.
///
/// Shows the first N characters, then redacts the rest with asterisks.
/// Always shows at least 4 asterisks to prevent length leakage.
///
/// If the value has 4 or fewer characters, outputs just 4 asterisks.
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
/// assert_eq!(fixed::<4>("test1"), "test****"); // 1 char redacted, but min 4 asterisks
/// assert_eq!(fixed::<4>("abc"), "****"); // short input = 4 asterisks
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

        // Short inputs are completely replaced with 4 asterisks
        if len <= 4 {
            return write!(f, "****");
        }

        for c in s.chars().take(N) {
            write!(f, "{c}")?;
        }

        // Always show at least 4 asterisks
        let asterisk_count = (len - N).max(4);
        for _ in 0..asterisk_count {
            write!(f, "*")?;
        }
        Ok(())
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
        assert_eq!(fixed::<4>("test1"), "test****"); // 1 char redacted, but min 4 asterisks
        assert_eq!(fixed::<4>("test1234"), "test****"); // exactly 4 chars redacted
        assert_eq!(fixed::<4>("test12345"), "test*****"); // 5 chars redacted
    }

    #[test]
    fn test_fixed_2() {
        assert_eq!(fixed::<2>("test1"), "te****"); // 3 chars redacted, but min 4 asterisks
        assert_eq!(fixed::<2>("testing"), "te*****"); // 5 chars redacted
    }

    #[test]
    fn test_short_input() {
        // 4 or fewer chars = just 4 asterisks
        assert_eq!(fixed::<4>("abc"), "****");
        assert_eq!(fixed::<4>("ab"), "****");
        assert_eq!(fixed::<4>("test"), "****");
        assert_eq!(fixed::<4>(""), "****");
    }

    #[test]
    fn test_fixed_0() {
        assert_eq!(fixed::<0>("testing"), "*******"); // all 7 chars redacted
        assert_eq!(fixed::<0>("test"), "****"); // short input
    }

    #[test]
    fn test_unicode() {
        assert_eq!(fixed::<4>("안녕하세요한글"), "안녕하세****"); // 3 chars redacted, but min 4 asterisks
    }
}
