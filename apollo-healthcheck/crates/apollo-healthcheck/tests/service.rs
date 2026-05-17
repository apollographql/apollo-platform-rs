use apollo_configuration::parse_yaml;
use apollo_healthcheck::config::HealthEndpointsConfig;
use apollo_healthcheck::{HealthEndpoints, LivenessSignal, ReadinessSignal, StartupLatch};
use axum::Router;
use axum::body::Body;
use axum::routing::get;
use http::{Request, StatusCode};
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
fn req(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

// --- into_router ---

#[tokio::test]
async fn into_router_registers_all_three_endpoints() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let router = svc.into_router();

    for path in ["/health/live", "/health/ready", "/health/startup"] {
        let resp = router.clone().oneshot(req(path)).await.unwrap();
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
        .into_router()
        .oneshot(req("/health/live"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn readiness_with_no_indicators_returns_200() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let resp = svc
        .into_router()
        .oneshot(req("/health/ready"))
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn startup_with_no_indicator_returns_200() {
    let svc = HealthEndpoints::builder(default_config()).build();
    let resp = svc
        .into_router()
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
        .into_router()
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
        .into_router()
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
        .into_router()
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
        .build();
    let router = svc.into_router();

    let resp = router.clone().oneshot(req("/health/live")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

    signal.set_healthy();
    let resp = router.clone().oneshot(req("/health/live")).await.unwrap();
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
        .into_router()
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
        .into_router()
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
        .into_router()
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
        .build();
    let router = svc.into_router();

    let resp = router.clone().oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);

    signal.clear();
    let resp = router.clone().oneshot(req("/health/ready")).await.unwrap();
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
        .into_router()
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
        .into_router()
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
        .into_router()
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
        .into_router()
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
async fn custom_paths_are_used_by_into_router() {
    let svc = HealthEndpoints::builder(custom_paths_config()).build();
    let router = svc.into_router();

    for path in ["/custom/live", "/custom/ready", "/custom/startup"] {
        let resp = router.clone().oneshot(req(path)).await.unwrap();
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

// --- individual handler methods ---

#[tokio::test]
async fn liveness_handler_works_without_readiness_or_startup() {
    let (_signal, indicator) = LivenessSignal::pair("process");
    let svc = HealthEndpoints::builder(default_config())
        .liveness(indicator)
        .build();

    // Build a router using only the liveness handler — no readiness or startup registered.
    let router = Router::new().route(svc.liveness_path(), get(svc.liveness_handler()));

    let resp = router.oneshot(req("/health/live")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}

#[tokio::test]
async fn readiness_handler_works_without_other_indicators() {
    let (signal, indicator) = ReadinessSignal::pair("backpressure");
    signal.report_unhealthy("overloaded");
    let svc = HealthEndpoints::builder(default_config())
        .readiness(indicator)
        .build();

    let router = Router::new().route(svc.readiness_path(), get(svc.readiness_handler()));

    let resp = router.oneshot(req("/health/ready")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn startup_handler_works_without_other_indicators() {
    let (_latch, indicator) = StartupLatch::pair("init");
    let svc = HealthEndpoints::builder(default_config())
        .startup(indicator)
        .build();

    // Not yet started — should be 503.
    let router = Router::new().route(svc.startup_path(), get(svc.startup_handler()));
    let resp = router.oneshot(req("/health/startup")).await.unwrap();
    assert_eq!(resp.status(), StatusCode::SERVICE_UNAVAILABLE);
}
