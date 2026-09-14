//! Integration tests against a live MinIO instance started via Testcontainers.
//!
//! These tests verify that the chunked SigV4 wire format is accepted by a real
//! S3-compatible server, not just that the signing math passes unit checks.
//!
//! Requires Docker. On macOS CI (GitHub Actions), Docker is unavailable so the
//! tests are skipped via `#[cfg_attr]`.

use apollo_configuration::ParseYamlOptions;
use apollo_configuration::expansion::MapVariables;
use apollo_configuration::parse_yaml;
use apollo_http_client::{HttpClient, HttpClientConfig};
use apollo_http_sigv4::{SigV4Config, SigV4SigningLayer};
use bytes::Bytes;
use http::Method;
use http_body_util::{BodyExt as _, Full};
use indoc::indoc;
use std::collections::HashMap;
use testcontainers_modules::minio::MinIO;
use testcontainers_modules::testcontainers::ImageExt as _;
use testcontainers_modules::testcontainers::runners::AsyncRunner as _;
use tower::ServiceExt as _;

const MINIO_PORT: u16 = 9000;
/// `minio/minio` now requires authentication to pull, so the upstream image the
/// testcontainers module names is unreachable from CI. Silo is a fork that kept the
/// container contract: the same port, the same `MINIO_ROOT_*` credentials, and the same
/// release-tag scheme.
const IMAGE_NAME: &str = "pgsty/silo";
const IMAGE_TAG: &str = "RELEASE.2026-09-03T13-18-01Z";
const ACCESS_KEY: &str = "minioadmin";
const SECRET_KEY: &str = "minioadmin";

const MINIO_SETUP_ERR: &str = r#"Could not start MinIO container.
This may be because Docker was not reachable.
If you are running Colima on macOS, you may need to set $DOCKER_HOST:
    export DOCKER_HOST="unix://$HOME/.colima/default/docker.sock"

panic reason"#;

/// Parse a `SigV4Config` substituting `ACCESS_KEY`, `SECRET_KEY`, `CHUNK_SIZE`,
/// and `THRESHOLD` via `${env.*}` placeholders.
fn sigv4_config(yaml: &str, extra_vars: &[(&str, &str)]) -> SigV4Config {
    let mut vars = HashMap::from([
        ("ACCESS_KEY".to_owned(), ACCESS_KEY.to_owned()),
        ("SECRET_KEY".to_owned(), SECRET_KEY.to_owned()),
    ]);
    for (k, v) in extra_vars {
        vars.insert(k.to_string(), v.to_string());
    }
    parse_yaml(
        yaml,
        &ParseYamlOptions::default().add_variables(MapVariables(vars)),
    )
    .expect("config should parse")
}

fn buffered_config() -> SigV4Config {
    sigv4_config(
        indoc! {r#"
            region: us-east-1
            service_name: s3
            credentials:
              hardcoded:
                access_key_id: ${env.ACCESS_KEY}
                secret_access_key: ${env.SECRET_KEY}
        "#},
        &[],
    )
}

fn chunked_config(chunk_size: &str, threshold: &str) -> SigV4Config {
    sigv4_config(
        indoc! {r#"
            region: us-east-1
            service_name: s3
            credentials:
              hardcoded:
                access_key_id: ${env.ACCESS_KEY}
                secret_access_key: ${env.SECRET_KEY}
            body_signing:
              chunked:
                threshold: ${env.THRESHOLD}
                chunk_size: ${env.CHUNK_SIZE}
        "#},
        &[("CHUNK_SIZE", chunk_size), ("THRESHOLD", threshold)],
    )
}

/// PUT `/{bucket}` to create the bucket.
async fn create_bucket(
    layer: &SigV4SigningLayer,
    http_client: &HttpClient,
    endpoint: &str,
    bucket: &str,
) {
    let req: http::Request<Full<Bytes>> = http::Request::builder()
        .method(Method::PUT)
        .uri(format!("{endpoint}/{bucket}"))
        .body(Full::new(Bytes::new()))
        .unwrap();

    let resp = tower::ServiceBuilder::new()
        .layer(layer.clone())
        .service(http_client.clone())
        .oneshot(req)
        .await
        .unwrap();

    assert!(
        resp.status().is_success(),
        "create bucket failed with status {}",
        resp.status()
    );
}

/// PUT an object with the given body, asserting a success response.
async fn put_object(layer: &SigV4SigningLayer, http_client: &HttpClient, uri: &str, body: Bytes) {
    let req: http::Request<Full<Bytes>> = http::Request::builder()
        .method(Method::PUT)
        .uri(uri)
        .body(Full::new(body))
        .unwrap();

    let resp = tower::ServiceBuilder::new()
        .layer(layer.clone())
        .service(http_client.clone())
        .oneshot(req)
        .await
        .unwrap();

    assert!(
        resp.status().is_success(),
        "PUT {uri} failed with status {}",
        resp.status()
    );
}

/// GET the object and return its body bytes.
async fn get_object(layer: &SigV4SigningLayer, http_client: &HttpClient, uri: &str) -> Bytes {
    let req: http::Request<Full<Bytes>> = http::Request::builder()
        .method(Method::GET)
        .uri(uri)
        .body(Full::new(Bytes::new()))
        .unwrap();

    let resp = tower::ServiceBuilder::new()
        .layer(layer.clone())
        .service(http_client.clone())
        .oneshot(req)
        .await
        .unwrap();

    assert!(
        resp.status().is_success(),
        "GET {uri} failed with status {}",
        resp.status()
    );

    resp.into_body()
        .collect()
        .await
        .expect("response body should be readable")
        .to_bytes()
}

/// Upload `body` via the chunked layer, then GET it back through the buffered
/// layer and assert the bytes are identical.
async fn upload_and_verify(
    chunked_layer: &SigV4SigningLayer,
    buffered_layer: &SigV4SigningLayer,
    http_client: &HttpClient,
    uri: &str,
    body: Bytes,
) {
    put_object(chunked_layer, http_client, uri, body.clone()).await;
    let received = get_object(buffered_layer, http_client, uri).await;
    assert_eq!(
        received,
        body,
        "content mismatch at {uri}: uploaded {} bytes, received {} bytes",
        body.len(),
        received.len()
    );
}

/// One row in the parameterised upload matrix.
struct Case {
    /// Short label used in the S3 object key.
    label: &'static str,
    /// Body size in bytes.
    body_size: usize,
    /// `chunk_size` YAML value (e.g. `"8 KiB"` or `"8192"`).
    chunk_size: &'static str,
    /// `threshold` YAML value. Usually the same as `chunk_size` but can be
    /// larger to test the two-knob configuration.
    threshold: &'static str,
}

#[tokio::test]
#[cfg_attr(
    all(ci, target_os = "macos"),
    ignore = "Docker not available in macOS CI"
)]
async fn chunked_signing_upload_accepted_by_minio() {
    let container = MinIO::default()
        .with_name(IMAGE_NAME)
        .with_tag(IMAGE_TAG)
        .start()
        .await
        .expect(MINIO_SETUP_ERR);
    let host = container.get_host().await.unwrap();
    let port = container.get_host_port_ipv4(MINIO_PORT).await.unwrap();
    let endpoint = format!("http://{host}:{port}");

    let http_client = HttpClient::new(&HttpClientConfig::default()).unwrap();

    // Buffered layer — used for bucket creation and GET verification.
    let buffered_layer = SigV4SigningLayer::new(&buffered_config(), http_client.clone()).await;

    create_bucket(&buffered_layer, &http_client, &endpoint, "test-bucket").await;

    // Body sizes are chosen to exercise distinct chunk boundaries:
    //   - one byte over the threshold         → chunked fires, one partial chunk
    //   - exactly N × chunk_size              → N whole chunks, no remainder
    //   - N × chunk_size + 1                  → N whole chunks + a 1-byte remainder
    //   - many chunks                         → long signature chain
    //   - threshold > chunk_size              → tests the two-knob configuration;
    //                                           bodies in (chunk_size, threshold]
    //                                           use buffered mode while bodies
    //                                           above threshold use chunked
    let cases = vec![
        // threshold == chunk_size cases
        Case {
            label: "one-byte-over",
            body_size: 8_193,
            chunk_size: "8 KiB",
            threshold: "8 KiB",
        },
        Case {
            label: "two-full-chunks",
            body_size: 16_384,
            chunk_size: "8 KiB",
            threshold: "8 KiB",
        },
        Case {
            label: "two-chunks-plus-1",
            body_size: 16_385,
            chunk_size: "8 KiB",
            threshold: "8 KiB",
        },
        Case {
            label: "many-chunks",
            body_size: 100_000,
            chunk_size: "8 KiB",
            threshold: "8 KiB",
        },
        // larger chunk size
        Case {
            label: "larger-chunk-size",
            body_size: 65_537,
            chunk_size: "16384",
            threshold: "16384",
        },
        // threshold > chunk_size: bodies up to and including the threshold use
        // buffered mode; only bodies above the threshold go through chunked.
        // Here threshold = 24 KiB and chunk_size = 8 KiB.
        Case {
            label: "threshold-gt-chunk",
            body_size: 24_577,
            chunk_size: "8 KiB",
            threshold: "24576",
        },
    ];

    for case in &cases {
        let layer = SigV4SigningLayer::new(
            &chunked_config(case.chunk_size, case.threshold),
            http_client.clone(),
        )
        .await;

        let uri = format!("{endpoint}/test-bucket/{}", case.label);
        let body = Bytes::from(vec![b'x'; case.body_size]);

        upload_and_verify(&layer, &buffered_layer, &http_client, &uri, body).await;
    }
}
