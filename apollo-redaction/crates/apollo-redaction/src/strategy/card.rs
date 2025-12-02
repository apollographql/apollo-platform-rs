use crate::RedactionStrategy;
use std::fmt;

/// Redact credit card numbers while preserving format.
///
/// Replaces all digits except the last 4 with asterisks, preserving
/// any separators (spaces, dashes) in their original positions.
///
/// ```rust
/// use apollo_redaction::Redacted;
/// use apollo_redaction::strategy::CardRedactor;
///
/// fn card(input: &str) -> String {
///     Redacted::<_, CardRedactor>::new(input).to_string()
/// }
///
/// assert_eq!(card("4242424242424242"), "************4242");
/// assert_eq!(card("4242-4242-4242-4242"), "****-****-****-4242");
/// assert_eq!(card("4242 4242 4242 4242"), "**** **** **** 4242");
/// ```
#[derive(Default, Clone)]
pub struct CardRedactor;

impl<T: AsRef<str>> RedactionStrategy<T> for CardRedactor {
    fn display(&self, value: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = value.as_ref();

        // Count total digits to determine how many to redact
        let total_digits = s.chars().filter(|c| c.is_ascii_digit()).count();
        let redact_count = total_digits.saturating_sub(4);

        // Single pass: redact first N digits, preserve everything else
        let mut digits_seen = 0;
        for c in s.chars() {
            if c.is_ascii_digit() {
                if digits_seen < redact_count {
                    write!(f, "*")?;
                } else {
                    write!(f, "{c}")?;
                }
                digits_seen += 1;
            } else {
                write!(f, "{c}")?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Redacted;

    fn card(input: &str) -> String {
        Redacted::<_, CardRedactor>::new(input).to_string()
    }

    #[test]
    fn test_plain_card() {
        assert_eq!(card("4242424242424242"), "************4242");
    }

    #[test]
    fn test_amex() {
        assert_eq!(card("378282246310005"), "***********0005");
    }

    #[test]
    fn test_19_digit_card() {
        assert_eq!(card("6011000000000000000"), "***************0000");
    }

    #[test]
    fn test_short_input() {
        // No redaction if <= 4 digits
        assert_eq!(card("123"), "123");
        assert_eq!(card("1234"), "1234");
    }

    #[test]
    fn test_with_dashes() {
        assert_eq!(card("4242-4242-4242-4242"), "****-****-****-4242");
    }

    #[test]
    fn test_with_spaces() {
        assert_eq!(card("4242 4242 4242 4242"), "**** **** **** 4242");
    }

    #[test]
    fn test_leading_trailing_spaces() {
        assert_eq!(card("  4242424242424242  "), "  ************4242  ");
    }

    #[test]
    fn test_mixed_formatting() {
        assert_eq!(card(" 4242-4242 4242-4242 "), " ****-**** ****-4242 ");
    }

    #[test]
    fn test_no_digits() {
        assert_eq!(card("no digits here"), "no digits here");
    }
}
