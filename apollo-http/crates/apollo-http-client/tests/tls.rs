//! Integration tests for TLS configuration (custom CA bundle and mTLS).
#![allow(unused_imports)]

#[macro_use]
mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use apollo_http_client::{HttpBody, HttpClient, HttpClientConfig, HttpClientError};
use axum::Router;
use axum::routing::get;
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use hyper::server::conn::http1;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use indoc::indoc;
use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, DnType, IsCa, KeyPair};
use rustls::ServerConfig;
use rustls::crypto::aws_lc_rs as aws_lc_rs_crypto;
use rustls_pki_types::pem::PemObject;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt as _;

use common::*;

// ---------------------------------------------------------------------------
// Cert fixtures
// ---------------------------------------------------------------------------

/// A self-signed CA together with a leaf cert it signed.
///
/// Both PEM and DER forms are exposed because rustls server APIs take DER
/// while the apollo-http-client config takes PEM.
struct Pki {
    ca_pem: String,
    leaf_cert_pem: String,
    leaf_cert_der: rustls::pki_types::CertificateDer<'static>,
    leaf_key_pem: String,
    leaf_key_der: rustls::pki_types::PrivateKeyDer<'static>,
}

/// Generates a CA-issued leaf identity. `sans` populates the leaf's
/// `subjectAltName` (empty for client identities, `["127.0.0.1"]` for the
/// `127.0.0.1` test server). `label` differentiates DN values when multiple
/// PKIs coexist in a single test.
fn generate_pki(sans: &[&str], label: &str) -> Pki {
    let ca_key = KeyPair::generate().unwrap();
    let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(DnType::CommonName, format!("apollo-http-client {label} CA"));
    let ca = CertifiedIssuer::self_signed(ca_params, ca_key).unwrap();

    let leaf_key = KeyPair::generate().unwrap();
    let san_strings: Vec<String> = sans.iter().map(|s| (*s).to_string()).collect();
    let mut leaf_params = CertificateParams::new(san_strings).unwrap();
    leaf_params.distinguished_name.push(
        DnType::CommonName,
        format!("apollo-http-client {label} leaf"),
    );
    let leaf_cert = leaf_params.signed_by(&leaf_key, &ca).unwrap();

    Pki {
        ca_pem: ca.pem(),
        leaf_cert_pem: leaf_cert.pem(),
        leaf_cert_der: leaf_cert.der().clone(),
        leaf_key_pem: leaf_key.serialize_pem(),
        leaf_key_der: rustls::pki_types::PrivateKeyDer::Pkcs8(leaf_key.serialize_der().into()),
    }
}

/// Convenience wrapper for the common case of a TLS-server identity at
/// `127.0.0.1`.
fn generate_server_pki() -> Pki {
    generate_pki(&["127.0.0.1"], "server")
}

/// Convenience wrapper for an mTLS client identity (no SANs).
fn generate_client_pki() -> Pki {
    generate_pki(&[], "client")
}

/// Spawns an HTTP/1.1 TLS server using the supplied cert and key. The server
/// answers `GET /` with `"hello"`.
async fn spawn_tls_server(
    cert: rustls::pki_types::CertificateDer<'static>,
    key: rustls::pki_types::PrivateKeyDer<'static>,
) -> SocketAddr {
    spawn_tls_server_with_client_auth(cert, key, None).await
}

/// Spawns an HTTP/1.1 TLS server, optionally requiring client authentication
/// against the supplied client-CA PEM.
async fn spawn_tls_server_with_client_auth(
    cert: rustls::pki_types::CertificateDer<'static>,
    key: rustls::pki_types::PrivateKeyDer<'static>,
    client_ca_pem: Option<&str>,
) -> SocketAddr {
    let provider = Arc::new(aws_lc_rs_crypto::default_provider());
    let builder = ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap();

    let builder = match client_ca_pem {
        None => builder.with_no_client_auth(),
        Some(pem) => {
            let mut roots = rustls::RootCertStore::empty();
            for cert in rustls::pki_types::CertificateDer::pem_slice_iter(pem.as_bytes()) {
                roots.add(cert.unwrap()).unwrap();
            }
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                Arc::new(roots),
                provider,
            )
            .build()
            .unwrap();
            builder.with_client_cert_verifier(verifier)
        }
    };

    let server_config = builder.with_single_cert(vec![cert], key).unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(server_config));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let router: Router = Router::new().route("/", get(|| async { "hello" }));

    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let acceptor = acceptor.clone();
            let router = router.clone();
            tokio::spawn(async move {
                let Ok(tls_stream) = acceptor.accept(stream).await else {
                    return;
                };
                let io = TokioIo::new(tls_stream);
                let svc = TowerToHyperService::new(router);
                http1::Builder::new().serve_connection(io, svc).await.ok();
            });
        }
    });

    addr
}

async fn get_https(client: &HttpClient, addr: SocketAddr) -> Result<String, HttpClientError> {
    let req = http::Request::builder()
        .method(http::Method::GET)
        .uri(format!("https://{addr}/"))
        .body(empty_body())
        .unwrap();
    let resp = client.clone().oneshot(req).await?;
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    Ok(String::from_utf8(bytes.to_vec()).unwrap())
}

// ---------------------------------------------------------------------------
// Success paths
// ---------------------------------------------------------------------------

/// `certificate_authorities` containing the CA that signed the server cert,
/// with the native store disabled, accepts the connection.
#[tokio::test]
async fn bundle_only_trust_accepts_signed_server() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    let client = new_client(&parse_config_with_vars(
        indoc! {r#"
            tls:
              use_native_certificate_store: false
              certificate_authorities: ${env.CA_PEM}
        "#},
        &[("CA_PEM", &pki.ca_pem)],
    ));

    let body = get_https(&client, addr).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

/// With the native store enabled and the supplied CA also trusted, the
/// connection still succeeds.
#[tokio::test]
async fn bundle_plus_native_trust_accepts_signed_server() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    let client = new_client(&parse_config_with_vars(
        indoc! {r#"
            tls:
              use_native_certificate_store: true
              certificate_authorities: ${env.CA_PEM}
        "#},
        &[("CA_PEM", &pki.ca_pem)],
    ));

    let body = get_https(&client, addr).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

/// Two CA certs concatenated into a single PEM bundle: a connection signed by
/// either CA is accepted.
#[tokio::test]
async fn multi_cert_pem_is_supported() {
    let pki_a = generate_server_pki();
    let pki_b = generate_server_pki();
    let addr_b = spawn_tls_server(pki_b.leaf_cert_der, pki_b.leaf_key_der).await;

    let bundle = format!("{}{}", pki_a.ca_pem, pki_b.ca_pem);
    let client = new_client(&parse_config_with_vars(
        indoc! {r#"
            tls:
              use_native_certificate_store: false
              certificate_authorities: ${env.CA_PEM}
        "#},
        &[("CA_PEM", &bundle)],
    ));

    let body = get_https(&client, addr_b).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

// ---------------------------------------------------------------------------
// Rejection paths (runtime)
// ---------------------------------------------------------------------------

/// With only the native store trusted, a server using a private CA the host
/// has never seen is rejected during the TLS handshake.
#[tokio::test]
async fn native_only_rejects_unknown_ca() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    // Default config: native store only, no supplied CA bundle.
    let client = new_client(&parse_config("{}"));
    let err = get_https(&client, addr)
        .await
        .expect_err("untrusted CA should be rejected");
    assert!(
        matches!(err, HttpClientError::Transport { .. }),
        "expected Transport error, got {err:?}"
    );
}

/// With `use_native_certificate_store: false` and a CA bundle that does not
/// cover the server, the handshake is rejected — the native store is excluded
/// even when it would otherwise vouch for the server.
#[tokio::test]
async fn bundle_only_rejects_server_signed_by_native_ca() {
    let server_pki = generate_server_pki();
    let other_pki = generate_server_pki();
    let addr = spawn_tls_server(server_pki.leaf_cert_der, server_pki.leaf_key_der).await;

    // Bundle trusts `other_pki.ca_pem`, which did not sign the server cert.
    let client = new_client(&parse_config_with_vars(
        indoc! {r#"
            tls:
              use_native_certificate_store: false
              certificate_authorities: ${env.CA_PEM}
        "#},
        &[("CA_PEM", &other_pki.ca_pem)],
    ));
    let err = get_https(&client, addr)
        .await
        .expect_err("server signed by an out-of-bundle CA should be rejected");
    assert!(
        matches!(err, HttpClientError::Transport { .. }),
        "expected Transport error, got {err:?}"
    );
}

/// A TLS handshake failure against an untrusted server does not leave a broken
/// entry in the connection pool. The client must attempt a fresh connection on
/// each request rather than propagating a cached failure.
#[tokio::test]
async fn tls_handshake_failure_does_not_cache_failed_entry() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    // Default config: native store only — the private CA is not trusted.
    let client = new_client(&parse_config("{}"));

    // Request #1: TLS handshake fails (untrusted CA).
    let err = get_https(&client, addr)
        .await
        .expect_err("untrusted CA should be rejected");
    assert!(
        matches!(err, HttpClientError::Transport { .. }),
        "expected Transport error on first request, got {err:?}"
    );

    // Request #2: must also fail with a Transport error, not a cached broken-connection
    // error. A stale broken entry would surface as a different error variant.
    let err = get_https(&client, addr)
        .await
        .expect_err("untrusted CA should still be rejected");
    assert!(
        matches!(err, HttpClientError::Transport { .. }),
        "expected Transport error on second request, got {err:?}"
    );
}

// ---------------------------------------------------------------------------
// Build-time errors
// ---------------------------------------------------------------------------

/// Garbage in `certificate_authorities` fails at client construction. Both
/// non-PEM input and PEM with only non-certificate blocks produce an empty
/// iterator — the exact distinction is not load-bearing for the caller.
#[test]
fn invalid_pem_returns_error_at_construction() {
    let config = parse_config(indoc! {"
        tls:
          certificate_authorities: not pem
    "});
    let err = expect_build_err(&config);
    assert!(
        matches!(err, HttpClientError::TlsCertificateAuthoritiesEmpty),
        "expected TlsCertificateAuthoritiesEmpty, got {err:?}"
    );
}

/// A PEM file with only non-certificate blocks fails the build with
/// `TlsCertificateAuthoritiesEmpty`.
#[test]
fn pem_with_no_certificates_returns_error() {
    let config = parse_config(indoc! {"
        tls:
          certificate_authorities: |
            -----BEGIN PRIVATE KEY-----
            MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg
            -----END PRIVATE KEY-----
    "});
    let err = expect_build_err(&config);
    assert!(
        matches!(err, HttpClientError::TlsCertificateAuthoritiesEmpty),
        "expected TlsCertificateAuthoritiesEmpty, got {err:?}"
    );
}

/// Disabling the native store without supplying any CA bundle leaves the
/// client with no trust anchors and fails fast at construction.
#[test]
fn no_trust_anchors_returns_error() {
    let config = parse_config(indoc! {"
        tls:
          use_native_certificate_store: false
    "});
    let err = expect_build_err(&config);
    assert!(
        matches!(err, HttpClientError::TlsNoTrustAnchors),
        "expected TlsNoTrustAnchors, got {err:?}"
    );
}

/// `tls.danger_accept_invalid_certs: true` accepts an untrusted server cert
/// without any trust anchors configured.
#[tokio::test]
async fn danger_accept_invalid_certs_bypasses_verification() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    let client = new_client(&parse_config(indoc! {"
        tls:
          use_native_certificate_store: false
          danger_accept_invalid_certs: true
    "}));

    let body = get_https(&client, addr).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

// ---------------------------------------------------------------------------
// mTLS (client authentication)
// ---------------------------------------------------------------------------

/// With a valid client cert/key pair, a server requiring mTLS accepts the
/// connection.
#[tokio::test]
async fn mtls_handshake_succeeds_when_client_cert_is_trusted() {
    let server_pki = generate_server_pki();
    let client_pki = generate_client_pki();
    let addr = spawn_tls_server_with_client_auth(
        server_pki.leaf_cert_der,
        server_pki.leaf_key_der,
        Some(&client_pki.ca_pem),
    )
    .await;

    let client = new_client(&parse_mtls_config(
        &server_pki.ca_pem,
        &client_pki.leaf_cert_pem,
        &client_pki.leaf_key_pem,
    ));

    let body = get_https(&client, addr).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

/// A client configured with `client_authentication` still connects fine to a
/// server that does not require it — the cert is offered but not required.
#[tokio::test]
async fn mtls_client_works_against_server_without_client_auth() {
    let server_pki = generate_server_pki();
    let client_pki = generate_client_pki();
    let addr = spawn_tls_server(server_pki.leaf_cert_der, server_pki.leaf_key_der).await;

    let client = new_client(&parse_mtls_config(
        &server_pki.ca_pem,
        &client_pki.leaf_cert_pem,
        &client_pki.leaf_key_pem,
    ));

    let body = get_https(&client, addr).await.expect("request succeeds");
    assert_eq!(body, "hello");
}

/// Garbage in `certificate_chain` fails at client construction.
#[test]
fn invalid_client_cert_chain_returns_error() {
    let client_pki = generate_client_pki();
    let err = expect_build_err(&parse_mtls_config(
        &client_pki.ca_pem,
        "not pem",
        &client_pki.leaf_key_pem,
    ));
    assert!(
        matches!(err, HttpClientError::TlsClientCertificateChainEmpty),
        "expected TlsClientCertificateChainEmpty, got {err:?}"
    );
}

/// Garbage in `key` fails at client construction.
#[test]
fn invalid_client_key_returns_error() {
    let client_pki = generate_client_pki();
    let err = expect_build_err(&parse_mtls_config(
        &client_pki.ca_pem,
        &client_pki.leaf_cert_pem,
        "not a key",
    ));
    assert!(
        matches!(err, HttpClientError::TlsClientKeyMissing),
        "expected TlsClientKeyMissing, got {err:?}"
    );
}

/// A client certificate paired with a private key from a different PKI is
/// rejected at build time with a dedicated error attributing the failure to
/// `tls.client_authentication`.
#[test]
fn mismatched_client_cert_and_key_return_client_auth_error() {
    let pki_a = generate_client_pki();
    let pki_b = generate_client_pki();
    let err = expect_build_err(&parse_mtls_config(
        &pki_a.ca_pem,
        &pki_a.leaf_cert_pem,
        &pki_b.leaf_key_pem,
    ));
    assert!(
        matches!(err, HttpClientError::TlsClientAuth { .. }),
        "expected TlsClientAuth, got {err:?}"
    );
}

/// An encrypted private key surfaces a dedicated error rather than the
/// generic "no key found" path.
#[test]
fn encrypted_client_key_returns_targeted_error() {
    let client_pki = generate_client_pki();
    let encrypted_key =
        "-----BEGIN ENCRYPTED PRIVATE KEY-----\nQUFBQUFBQUFB\n-----END ENCRYPTED PRIVATE KEY-----";
    let err = expect_build_err(&parse_mtls_config(
        &client_pki.ca_pem,
        &client_pki.leaf_cert_pem,
        encrypted_key,
    ));
    assert!(
        matches!(err, HttpClientError::TlsClientKeyEncrypted),
        "expected TlsClientKeyEncrypted, got {err:?}"
    );
}

#[tokio::test]
async fn builder_with_tls_config_uses_injected_ca() {
    let pki = generate_server_pki();
    let addr = spawn_tls_server(pki.leaf_cert_der, pki.leaf_key_der).await;

    // Build a ClientConfig that trusts the private CA.
    let provider = Arc::new(aws_lc_rs_crypto::default_provider());
    let mut root_store = rustls::RootCertStore::empty();
    for cert in rustls::pki_types::CertificateDer::pem_slice_iter(pki.ca_pem.as_bytes()) {
        root_store.add(cert.unwrap()).unwrap();
    }
    let client_config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(root_store)
        .with_no_client_auth();

    // Use a YAML config that would reject the server if consulted for TLS.
    let config = parse_config(indoc! {"
        tls:
          use_native_certificate_store: false
    "});

    let client = HttpClient::builder(config)
        .with_tls_config(Arc::new(client_config))
        .build()
        .expect("builder with injected TLS config succeeds");

    let body = get_https(&client, addr)
        .await
        .expect("request succeeds with injected CA");
    assert_eq!(body, "hello");
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Parses a TLS YAML config that trusts `server_ca_pem` and presents the given
/// client identity for mTLS. Reused across the mTLS tests so the YAML template
/// is declared once and PEM material flows in through `${env.…}` expansion.
fn parse_mtls_config(
    server_ca_pem: &str,
    client_cert_pem: &str,
    client_key_pem: &str,
) -> HttpClientConfig {
    parse_config_with_vars(
        indoc! {r#"
            tls:
              use_native_certificate_store: false
              certificate_authorities: ${env.CA_PEM}
              client_authentication:
                certificate_chain: ${env.CLIENT_CERT}
                key: ${env.CLIENT_KEY}
        "#},
        &[
            ("CA_PEM", server_ca_pem),
            ("CLIENT_CERT", client_cert_pem),
            ("CLIENT_KEY", client_key_pem),
        ],
    )
}

/// `HttpClient` does not implement `Debug`, so `expect_err()` can't be used —
/// this helper extracts the error from a failed construction with a friendly
/// panic message.
fn expect_build_err(config: &HttpClientConfig) -> HttpClientError {
    match HttpClient::new(config) {
        Ok(_) => panic!("expected HttpClient::new to fail"),
        Err(e) => e,
    }
}
