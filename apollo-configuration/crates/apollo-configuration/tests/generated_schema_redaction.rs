//! A guard on secret redaction for the schemas `#[configuration]` generates.
//!
//! A keyword the secret walk does not follow redacts the whole value it applies to rather than
//! printing a secret, which is safe but hides public values beside the secret. This covers every
//! shape the generator emits in one invalid document, so a `schemars` upgrade that emits a new
//! shape fails a test either way: a secret that prints, or a public value that no longer does.

use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_redaction::Redacted;
use indoc::indoc;
use miette::Diagnostic as _;

#[configuration]
struct Leaf {
    #[config(required)]
    secret: Redacted<String>,
    #[config(range(min = 1, max = 100))]
    port: u32,
}

#[configuration]
enum Mode {
    Direct {
        #[config(required)]
        token: Redacted<String>,
    },
    Pooled {
        size: u32,
    },
}

#[configuration]
struct Inline {
    secret: Redacted<String>,
}

#[configuration]
struct Flattened {
    #[serde(flatten)]
    inline: Inline,
    label: Option<String>,
}

#[configuration]
struct Everything {
    #[config(required)]
    leaf: Leaf,
    optional: Option<Leaf>,
    list: Vec<Leaf>,
    map: std::collections::HashMap<String, Redacted<String>>,
    mode: Option<Mode>,
    flattened: Option<Flattened>,
    recursive: Option<Box<Everything>>,
    duration: Option<apollo_configuration::types::Duration>,
    url: Option<apollo_configuration::types::Url>,
}

#[test]
fn every_generated_shape_hides_its_secrets_and_keeps_public_values() {
    let error = ConfigParser::<Everything>::builder()
        .build()
        .unwrap()
        .parse_yaml(indoc! {"
            leaf: {secret: secret-leaf, port: 1000}
            optional: {secret: secret-optional, port: 1001}
            list:
              - {secret: secret-list, port: 1002}
            map: {key: secret-map}
            mode:
              direct: {token: secret-mode}
            flattened: {secret: secret-flattened, label: public-label}
            recursive:
              leaf: {secret: secret-recursive, port: 1003}
            duration: 5s
            url: https://public.example/
        "})
        .unwrap_err();
    // The whole redacted document, not just the lines around each error.
    let source = error
        .source_code()
        .expect("the diagnostic carries the document");
    let document = source
        .read_span(&(0, 0).into(), 0, usize::MAX)
        .expect("readable document");
    let report = std::str::from_utf8(document.data()).expect("UTF-8 document");
    for secret in [
        "secret-leaf",
        "secret-optional",
        "secret-list",
        "secret-map",
        "secret-mode",
        "secret-flattened",
        "secret-recursive",
    ] {
        assert!(!report.contains(secret), "{secret} printed:\n{report}");
    }
    for public in [
        "1000",
        "1001",
        "1002",
        "1003",
        "public-label",
        "5s",
        "https://public.example/",
    ] {
        assert!(report.contains(public), "{public} redacted:\n{report}");
    }
}
