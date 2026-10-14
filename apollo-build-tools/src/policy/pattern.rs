//! Ruleset ref patterns, in GitHub's `fnmatch` syntax

/// Whether `name` matches `pattern`, where `*` stops at `/` and `**` doesn't.
pub(crate) fn matches(pattern: &str, name: &str) -> bool {
    fn go(pattern: &[u8], name: &[u8]) -> bool {
        match pattern {
            [] => name.is_empty(),
            [b'*', b'*', rest @ ..] => (0..=name.len()).any(|i| go(rest, &name[i..])),
            [b'*', rest @ ..] => (0..=name.len())
                .take_while(|&i| !name[..i].contains(&b'/'))
                .any(|i| go(rest, &name[i..])),
            [c, rest @ ..] => name.first() == Some(c) && go(rest, &name[1..]),
        }
    }
    go(pattern.as_bytes(), name.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn single_star_stays_within_a_segment() {
        assert!(matches("release/*", "release/jolly-farmer"));
        assert!(matches("release/*-prep", "release/jolly-farmer-prep"));
        assert!(!matches("release/*", "release/a/b"));
        assert!(!matches("release/*", "main"));
    }

    #[test]
    fn double_star_crosses_segments() {
        assert!(matches("lts/**", "lts/apollo-cache/0.4"));
    }
}
