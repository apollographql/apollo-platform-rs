use std::path::PathBuf;

use apollo_configuration::all;
use apollo_configuration::configuration;
use apollo_configuration::parse_yaml;
use apollo_configuration::types::{has_extension, is_dir, is_file, non_empty};
use miette::Diagnostic as _;
use serde::{Deserialize, Serialize};

#[configuration]
struct PathBufConfig {
    #[config(required)]
    path: PathBuf,
}

#[configuration]
struct IsFileConfig {
    #[config(required, validate = is_file)]
    path: PathBuf,
}

#[configuration]
struct IsDirConfig {
    #[config(required, validate = is_dir)]
    path: PathBuf,
}

#[test]
fn path_buf_parses() {
    let config: PathBufConfig = parse_yaml("path: /etc/hosts", &Default::default()).unwrap();
    assert_eq!(config.path, std::path::Path::new("/etc/hosts"));
}

#[test]
fn path_buf_no_existence_check_by_default() {
    parse_yaml::<PathBufConfig>(
        "path: /tmp/apollo-configuration-test-nonexistent-12345.txt",
        &Default::default(),
    )
    .expect("should accept a non-existent path without a validator");
}

// --- is_file ---

#[test]
fn is_file_rejects_missing_path() {
    let result = parse_yaml::<IsFileConfig>(
        "path: /tmp/apollo-configuration-test-nonexistent-12345.txt",
        &Default::default(),
    );
    let err = result.expect_err("should fail for missing path");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not accessible")),
        "expected 'is not accessible': {messages:?}"
    );
}

#[test]
fn is_file_rejects_directory() {
    let result = parse_yaml::<IsFileConfig>("path: /tmp", &Default::default());
    let err = result.expect_err("should fail for a directory");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not a file")),
        "expected 'is not a file': {messages:?}"
    );
}

#[test]
fn is_file_accepts_regular_file() {
    parse_yaml::<IsFileConfig>("path: /etc/hosts", &Default::default())
        .expect("should accept a regular file");
}

// --- non_empty ---

#[test]
fn non_empty_rejects_missing_path() {
    #[configuration]
    struct Config {
        #[config(required, validate = non_empty)]
        path: std::path::PathBuf,
    }

    let result = parse_yaml::<Config>(
        "path: /tmp/apollo-configuration-test-nonexistent-12345.txt",
        &Default::default(),
    );
    let err = result.expect_err("should fail for missing path");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not accessible")),
        "expected 'is not accessible': {messages:?}"
    );
}

#[test]
fn non_empty_rejects_empty_file() {
    #[configuration]
    struct Config {
        #[config(required, validate = non_empty)]
        path: std::path::PathBuf,
    }

    let tmp = tempfile::NamedTempFile::new().unwrap();
    let yaml = format!("path: {}", tmp.path().display());
    let result = parse_yaml::<Config>(&yaml, &Default::default());
    let err = result.expect_err("should fail for empty file");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("must not be empty")),
        "expected 'must not be empty': {messages:?}"
    );
}

#[test]
fn non_empty_accepts_non_empty_file() {
    #[configuration]
    struct Config {
        #[config(required, validate = non_empty)]
        path: std::path::PathBuf,
    }

    parse_yaml::<Config>("path: /etc/hosts", &Default::default())
        .expect("should accept a non-empty file");
}

// --- is_dir ---

#[test]
fn is_dir_rejects_missing_path() {
    let result = parse_yaml::<IsDirConfig>(
        "path: /tmp/apollo-configuration-test-nonexistent-12345",
        &Default::default(),
    );
    let err = result.expect_err("should fail for missing path");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not accessible")),
        "expected 'is not accessible': {messages:?}"
    );
}

#[test]
fn is_dir_rejects_file() {
    let result = parse_yaml::<IsDirConfig>("path: /etc/hosts", &Default::default());
    let err = result.expect_err("should fail for a regular file");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains("is not a directory")),
        "expected 'is not a directory': {messages:?}"
    );
}

#[test]
fn is_dir_accepts_directory() {
    parse_yaml::<IsDirConfig>("path: /tmp", &Default::default())
        .expect("should accept a directory");
}

// --- composition via all! ---

#[test]
fn validators_can_be_composed_with_all() {
    #[configuration]
    struct TlsConfig {
        #[config(required, validate = all!(is_file, has_extension("pem")))]
        certificate: PathBuf,
    }

    // Fails: path doesn't exist
    let result = parse_yaml::<TlsConfig>(
        "certificate: /tmp/apollo-configuration-test-nonexistent.pem",
        &Default::default(),
    );
    assert!(result.is_err(), "should fail for missing file");

    // Fails: exists but not a .pem
    let result = parse_yaml::<TlsConfig>("certificate: /etc/hosts", &Default::default());
    let err = result.expect_err("should fail for wrong extension");
    let messages: Vec<String> = err
        .related()
        .into_iter()
        .flatten()
        .map(|d| format!("{d}"))
        .collect();
    assert!(
        messages.iter().any(|m| m.contains(".pem")),
        "expected .pem error: {messages:?}"
    );
}

// --- serde round-trip ---

#[derive(Debug, Deserialize, Serialize)]
struct SerializablePathBufConfig {
    path: PathBuf,
}

#[test]
fn path_buf_serializes() {
    let config: SerializablePathBufConfig = serde_yaml::from_str("path: /etc/hosts").unwrap();
    let yaml = serde_yaml::to_string(&config).unwrap();
    insta::assert_snapshot!(yaml, @"path: /etc/hosts\n");
}
