use apollo_configuration::ConfigError;
use apollo_configuration::ConfigParser;
use apollo_configuration::Configuration;
use apollo_configuration::configuration;

fn parse<T: Configuration>(yaml: &str) -> Result<T, ConfigError> {
    ConfigParser::builder().build()?.parse_yaml(yaml)
}

#[configuration]
struct Sections {
    no_settings: (),
}

#[test]
fn unit_section_accepts_only_absent_or_null() {
    for yaml in ["", "no_settings:", "no_settings: null"] {
        parse::<Sections>(yaml).unwrap_or_else(|err| panic!("{yaml:?} should parse: {err:?}"));
    }
    for yaml in ["no_settings: {}", "no_settings: {a: 1}"] {
        assert!(
            matches!(
                parse::<Sections>(yaml),
                Err(ConfigError::ValidationError(_))
            ),
            "{yaml:?} should be rejected"
        );
    }
}

// The parser reads an empty or `null` document as `{}` so that structs take their defaults,
// which the `null` schema of `()` then rejects: a document root of `()` accepts nothing.
#[test]
fn unit_document_root_rejects_every_document() {
    for yaml in ["", "null", "{}", "{a: 1}"] {
        assert!(
            matches!(parse::<()>(yaml), Err(ConfigError::ValidationError(_))),
            "{yaml:?} should be rejected"
        );
    }
}
