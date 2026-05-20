use apollo_configuration::parse_yaml;
use apollo_healthcheck::classifiers;
use apollo_healthcheck::config::HealthServiceConfig;
use apollo_healthcheck::{HealthReporterLayer, HealthService, ReadinessSignal};
use axum::body;
use axum::response::Response;
use http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::{ServiceBuilder, ServiceExt as _};

fn default_config() -> HealthServiceConfig {
    parse_yaml("{}", &Default::default()).unwrap()
}

fn req(uri: &str) -> Request<axum::body::Body> {
    Request::builder()
        .uri(uri)
        .body(axum::body::Body::empty())
        .unwrap()
}

async fn body_json(resp: Response) -> Value {
    let bytes = body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    serde_json::from_slice(&bytes).expect("response body is valid JSON")
}

// --- http_server_errors ---

#[tokio::test]
async fn http_server_errors_5xx_drives_readiness_probe_unhealthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Starts healthy
    let resp = health_router
        .clone()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );

    // Send a 503 through the layer
    ServiceBuilder::new()
        .layer(HealthReporterLayer::new(
            signal,
            classifiers::http_server_errors(),
        ))
        .service(tower::service_fn(|_: Request<()>| async {
            Ok::<_, String>(http::Response::builder().status(503).body(()).unwrap())
        }))
        .oneshot(Request::new(()))
        .await
        .unwrap();

    // Probe now reports unhealthy with the formatted reason
    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = body_json(resp).await;
    assert_eq!(body["status"], "unhealthy");
    assert_eq!(body["indicators"]["upstream"]["status"], "unhealthy");
    assert_eq!(
        body["indicators"]["upstream"]["reason"],
        "HTTP 503 Service Unavailable"
    );
}

#[tokio::test]
async fn http_server_errors_non_5xx_leaves_readiness_healthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Send a 404 through the layer — http_server_errors only fires on 5xx
    ServiceBuilder::new()
        .layer(HealthReporterLayer::new(
            signal,
            classifiers::http_server_errors(),
        ))
        .service(tower::service_fn(|_: Request<()>| async {
            Ok::<_, String>(http::Response::builder().status(404).body(()).unwrap())
        }))
        .oneshot(Request::new(()))
        .await
        .unwrap();

    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );
}

// --- http_errors ---

#[tokio::test]
async fn http_errors_non_2xx_drives_readiness_probe_unhealthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Starts healthy
    let resp = health_router
        .clone()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );

    // Send a 404 through the layer
    ServiceBuilder::new()
        .layer(HealthReporterLayer::new(signal, classifiers::http_errors()))
        .service(tower::service_fn(|_: Request<()>| async {
            Ok::<_, String>(http::Response::builder().status(404).body(()).unwrap())
        }))
        .oneshot(Request::new(()))
        .await
        .unwrap();

    // Probe reports unhealthy with the formatted reason
    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = body_json(resp).await;
    assert_eq!(body["status"], "unhealthy");
    assert_eq!(
        body["indicators"]["upstream"]["reason"],
        "HTTP 404 Not Found"
    );
}

#[tokio::test]
async fn http_errors_2xx_leaves_readiness_healthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Send a 200 through the layer
    ServiceBuilder::new()
        .layer(HealthReporterLayer::new(signal, classifiers::http_errors()))
        .service(tower::service_fn(|_: Request<()>| async {
            Ok::<_, String>(http::Response::builder().status(200).body(()).unwrap())
        }))
        .oneshot(Request::new(()))
        .await
        .unwrap();

    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );
}

// --- errors_only ---

#[tokio::test]
async fn errors_only_5xx_response_leaves_readiness_healthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Send a 503 through the layer — errors_only ignores response status
    ServiceBuilder::new()
        .layer(HealthReporterLayer::new(signal, classifiers::errors_only()))
        .service(tower::service_fn(|_: Request<()>| async {
            Ok::<_, String>(http::Response::builder().status(503).body(()).unwrap())
        }))
        .oneshot(Request::new(()))
        .await
        .unwrap();

    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );
}

#[tokio::test]
async fn errors_only_tower_error_drives_readiness_probe_unhealthy() {
    let (signal, indicator) = ReadinessSignal::pair("upstream");
    let health_router = HealthService::builder(default_config())
        .readiness(indicator)
        .build()
        .into_router();

    // Starts healthy
    let resp = health_router
        .clone()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(
        body_json(resp).await,
        json!({ "status": "healthy", "indicators": { "upstream": { "status": "healthy" } } })
    );

    // Tower error — errors_only relies on this for unhealthy transitions
    let _ = ServiceBuilder::new()
        .layer(HealthReporterLayer::new(signal, classifiers::errors_only()))
        .service(tower::service_fn(|_: Request<()>| async {
            Err::<http::Response<()>, _>(String::from("connection reset"))
        }))
        .oneshot(Request::new(()))
        .await;

    // Probe reports unhealthy with the tower error as the reason
    let resp = health_router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
    let body = body_json(resp).await;
    assert_eq!(body["status"], "unhealthy");
    assert_eq!(body["indicators"]["upstream"]["reason"], "connection reset");
}
