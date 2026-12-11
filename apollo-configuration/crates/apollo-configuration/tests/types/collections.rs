use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;

use apollo_configuration::ConfigParser;
use apollo_configuration::configuration;
use apollo_configuration::types::Url;

#[configuration]
struct VecConfig {
    #[config(required)]
    urls: Vec<Url>,
}

#[test]
fn vec_parses() {
    let config: VecConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        urls:
          - "https://example.com"
          - "https://api.example.com"
        "#,
        )
        .unwrap();

    assert_eq!(config.urls.len(), 2);
    assert_eq!(config.urls[0].as_str(), "https://example.com/");
    assert_eq!(config.urls[1].as_str(), "https://api.example.com/");
}

#[test]
fn vec_empty_parses() {
    let config: VecConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("urls: []")
        .unwrap();
    assert!(config.urls.is_empty());
}

#[configuration]
struct HashMapConfig {
    #[config(required)]
    endpoints: HashMap<String, Url>,
}

#[test]
fn hashmap_parses() {
    let config: HashMapConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        endpoints:
          api: "https://api.example.com"
          auth: "https://auth.example.com"
        "#,
        )
        .unwrap();

    assert_eq!(config.endpoints.len(), 2);
    assert_eq!(
        config.endpoints.get("api").unwrap().as_str(),
        "https://api.example.com/"
    );
}

#[test]
fn hashmap_empty_parses() {
    let config: HashMapConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml("endpoints: {}")
        .unwrap();
    assert!(config.endpoints.is_empty());
}

#[test]
fn hashmap_value_error_message() {
    let result = ConfigParser::<HashMapConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        endpoints:
          good: "https://example.com"
          bad: "://invalid"
        "#,
        );
    let err = result.expect_err("should fail to parse invalid URL");
    assert_eq!(
        format!("{err}"),
        "failed to parse value: relative URL without a base"
    );
}

#[test]
fn vecdeque_parses() {
    #[configuration]
    struct CollectionsConfig {
        #[config(required)]
        queue: VecDeque<Url>,
    }

    let config: CollectionsConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        queue: ["https://a.example.com", "https://b.example.com"]
        "#,
        )
        .unwrap();

    assert_eq!(config.queue.len(), 2);
    assert_eq!(config.queue[1].as_str(), "https://b.example.com/");
}

#[test]
fn vecdeque_error_message() {
    #[configuration]
    struct CollectionsConfig {
        #[config(required)]
        queue: VecDeque<Url>,
    }

    let result = ConfigParser::<CollectionsConfig>::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        queue: ["://a.example.com", "https://b.example.com"]
        "#,
        );
    let err = result.expect_err("should fail to parse invalid URL");
    assert_eq!(
        format!("{err}"),
        "failed to parse value: relative URL without a base"
    );
}

#[test]
fn btreemap_parses() {
    #[configuration]
    struct CollectionsConfig {
        #[config(required)]
        btree_map: BTreeMap<String, Url>,
    }

    let config: CollectionsConfig = ConfigParser::builder()
        .build()
        .unwrap()
        .parse_yaml(
            r#"
        btree_map:
          api: "https://api.example.com"
        "#,
        )
        .unwrap();

    assert_eq!(config.btree_map["api"].as_str(), "https://api.example.com/");
}
