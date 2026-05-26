use apollo_configuration::parse_yaml;
use apollo_healthcheck::config::HealthEndpointsConfig;
use apollo_healthcheck::{HealthEndpoints, LivenessSignal, ReadinessSignal, StartupLatch};
use bytes::Bytes;
use http::{Request, StatusCode};
use http_body_util::{BodyExt as _, Empty, Full};
use tower::ServiceExt as _;

fn default_config() -> HealthEndpointsConfig {
    parse_yaml("{}", &Default::default()).unwrap()
}

fn custom_paths_config() -> HealthEndpointsConfig {
    parse_yaml(
        indoc::indoc! {"
            paths:
              liveness: /custom/live
              readiness: /custom/ready
              startup: /custom/startup
        "},
        &Default::default(),
    )
    .unwrap()
}

/// Build a GET request to the given URI.
fn req(uri: &str) -> Request<Empty<Bytes>> {
    Request::builder().uri(uri).body(Empty::new()).unwrap()
}

// --- into_service ---

#[tokio::test]
async fn into_service_registers_all_three_endpoints() {
    let svc = HealthEndpoints::builder(default_config())
        .build()
        .into_service();

    for path in ["/health/live", "/health/ready", "/health/startup"] {
        let resp = svc.clone().oneshot(req(path)).await.unwrap();
        assert_ne!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "expected a registered route at {path}"
        );
    }
}

// --- no indicators (default 200) ---

#[tokio::test]
async fn liveness_with_no_indicators_returns_200() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/live"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn readiness_with_no_indicators_returns_200() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn startup_with_no_indicator_returns_200() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// --- liveness ---

#[tokio::test]
async fn liveness_returns_200_when_all_healthy() {
    let (_signal, indicator) = LivenessSignal::pair("process");
    let svc = HealthEndpoints::builder(default_config())
        .liveness(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/live"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn liveness_returns_503_when_any_unhealthy() {
    let (signal, indicator) = LivenessSignal::pair("process");
    signal.set_unhealthy("deadlock");
    let svc = HealthEndpoints::builder(default_config())
        .liveness(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/live"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn liveness_returns_503_when_one_of_many_is_unhealthy() {
    let (_ok_signal, ok_indicator) = LivenessSignal::pair("ok");
    let (bad_signal, bad_indicator) = LivenessSignal::pair("bad");
    bad_signal.set_unhealthy("oom");
    let svc = HealthEndpoints::builder(default_config())
        .liveness(ok_indicator)
        .liveness(bad_indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/live"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn liveness_returns_200_after_recovering_from_unhealthy() {
    let (signal, indicator) = LivenessSignal::pair("process");
    signal.set_unhealthy("deadlock");
    let svc = HealthEndpoints::builder(default_config())
        .liveness(indicator)
        .build()
        .into_service();

    let resp = svc.clone().oneshot(req("/health/live")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

    signal.set_healthy();
    let resp = svc.clone().oneshot(req("/health/live")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// --- readiness ---

#[tokio::test]
async fn readiness_returns_200_when_all_healthy() {
    let (_signal, indicator) = ReadinessSignal::pair("backpressure");
    let svc = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn readiness_returns_503_when_any_unhealthy() {
    let (signal, indicator) = ReadinessSignal::pair("backpressure");
    signal.report_unhealthy("queue depth exceeded");
    let svc = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn readiness_returns_503_when_one_of_many_is_unhealthy() {
    let (_ok_signal, ok_indicator) = ReadinessSignal::pair("ok");
    let (bad_signal, bad_indicator) = ReadinessSignal::pair("db");
    bad_signal.report_unhealthy("connection lost");
    let svc = HealthEndpoints::builder(default_config())
        .readiness(ok_indicator)
        .readiness(bad_indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn readiness_returns_200_after_recovering_from_unhealthy() {
    let (signal, indicator) = ReadinessSignal::pair("backpressure");
    signal.report_unhealthy("queue depth exceeded");
    let svc = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build()
        .into_service();

    let resp = svc.clone().oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

    signal.clear();
    let resp = svc.clone().oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

// --- startup ---

#[tokio::test]
async fn startup_returns_503_before_mark_started() {
    let (_latch, indicator) = StartupLatch::pair("init");
    let svc = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn startup_returns_200_after_mark_started() {
    let (latch, indicator) = StartupLatch::pair("init");
    latch.mark_started();
    let svc = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn startup_second_call_to_builder_overwrites_first() {
    let (_first_latch, first_indicator) = StartupLatch::pair("first");
    let (second_latch, second_indicator) = StartupLatch::pair("second");
    second_latch.mark_started();

    // The second .startup() call wins; first_indicator (not started) is discarded.
    let svc = HealthEndpoints::builder(default_config())
        .startup(first_indicator)
        .startup(second_indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn startup_remains_200_after_multiple_mark_started_calls() {
    let (latch, indicator) = StartupLatch::pair("init");
    latch.mark_started();
    latch.mark_started();
    let svc = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build();
    let resp = svc
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn path_accessors_return_default_paths() {
    let svc = HealthEndpoints::builder(default_config()).build();
    assert_eq!(svc.liveness_path(), "/health/live");
    assert_eq!(svc.readiness_path(), "/health/ready");
    assert_eq!(svc.startup_path(), "/health/startup");
}

// --- custom paths ---

#[tokio::test]
async fn custom_paths_are_used_by_into_service() {
    let svc = HealthEndpoints::builder(custom_paths_config())
        .build()
        .into_service();

    for path in ["/custom/live", "/custom/ready", "/custom/startup"] {
        let resp = svc.clone().oneshot(req(path)).await.unwrap();
        assert_ne!(
            resp.status(),
            StatusCode::NOT_FOUND,
            "expected a route at {path}"
        );
    }
}

#[tokio::test]
async fn path_accessors_return_configured_paths() {
    let svc = HealthEndpoints::builder(custom_paths_config()).build();
    assert_eq!(svc.liveness_path(), "/custom/live");
    assert_eq!(svc.readiness_path(), "/custom/ready");
    assert_eq!(svc.startup_path(), "/custom/startup");
}

// --- JSON response body ---

async fn body_json(resp: http::Response<Full<Bytes>>) -> serde_json::Value {
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn probe_response_content_type_is_application_json() {
    let svc = HealthEndpoints::builder(default_config())
        .build()
        .into_service();

    for path in ["/health/live", "/health/ready", "/health/startup"] {
        let resp = svc.clone().oneshot(req(path)).await.unwrap();
        assert_eq!(
            resp.headers()
                .get(http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/json"),
            "expected Content-Type: application/json at {path}"
        );
    }
}

#[tokio::test]
async fn readiness_body_is_healthy_when_all_indicators_healthy() {
    let (_signal, indicator) = ReadinessSignal::pair("backpressure");
    let resp = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build()
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();

    assert_eq!(
        body_json(resp).await,
        serde_json::json!({
            "status": "healthy",
            "indicators": {
                "backpressure": { "status": "healthy" }
            }
        })
    );
}

#[tokio::test]
async fn readiness_body_reports_reason_and_since_for_unhealthy_indicator() {
    let (signal, indicator) = ReadinessSignal::pair("backpressure");
    signal.report_unhealthy("queue depth exceeded");
    let resp = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build()
        .into_service()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();

    let json = body_json(resp).await;
    assert_eq!(json["status"], "unhealthy");
    let bp = &json["indicators"]["backpressure"];
    assert_eq!(bp["status"], "unhealthy");
    assert_eq!(bp["reason"], "queue depth exceeded");
    let since = bp["since"].as_str().expect("since must be a string");
    time::OffsetDateTime::parse(since, &time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| panic!("since must be RFC 3339, got {since:?}"));
}

#[tokio::test]
async fn startup_body_reports_pending_before_mark_started() {
    let (_latch, indicator) = StartupLatch::pair("init");
    let resp = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build()
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();

    assert_eq!(
        body_json(resp).await,
        serde_json::json!({
            "status": "unhealthy",
            "indicators": {
                "init": { "status": "pending" }
            }
        })
    );
}

#[tokio::test]
async fn startup_body_is_healthy_after_mark_started() {
    let (latch, indicator) = StartupLatch::pair("init");
    latch.mark_started();
    let resp = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build()
        .into_service()
        .oneshot(req("/health/startup"))
        .await
        .unwrap();

    assert_eq!(
        body_json(resp).await,
        serde_json::json!({
            "status": "healthy",
            "indicators": {
                "init": { "status": "healthy" }
            }
        })
    );
}
