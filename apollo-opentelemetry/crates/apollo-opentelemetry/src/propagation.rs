use std::sync::Arc;

use opentelemetry::propagation::TextMapCompositePropagator;
use opentelemetry::propagation::TextMapPropagator;
use opentelemetry::trace::FutureExt as _;
use opentelemetry::trace::WithContext;
use opentelemetry_aws::trace::XrayPropagator;
use opentelemetry_http::HeaderExtractor;
use opentelemetry_http::HeaderInjector;
use opentelemetry_sdk::propagation::BaggagePropagator;
use opentelemetry_sdk::propagation::TraceContextPropagator;

use crate::config::propagator::Propagator;
use crate::config::propagator::PropagatorConfig;

fn make_composite_propagator(propagators: &[Propagator]) -> TextMapCompositePropagator {
    TextMapCompositePropagator::new(
        propagators
            .iter()
            .map(|prop| -> Box<dyn TextMapPropagator + Send + Sync> {
                match prop {
                    Propagator::Tracecontext => Box::new(TraceContextPropagator::new()),
                    Propagator::Baggage => Box::new(BaggagePropagator::new()),
                    Propagator::Xray => Box::new(XrayPropagator::new()),
                    // FIXME(@goto-bus-stop): Need to write our own propagators for the other
                    // supported values?
                    _ => unimplemented!("{prop:?}"),
                }
            })
            .collect(),
    )
}

pub(crate) fn make_propagator(
    config: &PropagatorConfig,
) -> impl TextMapPropagator + Send + Sync + 'static {
    make_composite_propagator(&config.composite)
}

#[derive(Debug, Clone)]
pub(crate) struct HttpServerPropagatorLayer {
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl HttpServerPropagatorLayer {
    pub(crate) fn new(propagator: impl TextMapPropagator + Send + Sync + 'static) -> Self {
        Self {
            propagator: Arc::new(propagator),
        }
    }
}

impl<S> tower::Layer<S> for HttpServerPropagatorLayer {
    type Service = HttpServerPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpServerPropagator::new(inner, self.propagator.clone())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HttpClientPropagatorLayer {
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl HttpClientPropagatorLayer {
    pub(crate) fn new(propagator: impl TextMapPropagator + Send + Sync + 'static) -> Self {
        Self {
            propagator: Arc::new(propagator),
        }
    }
}

impl<S> tower::Layer<S> for HttpClientPropagatorLayer {
    type Service = HttpClientPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpClientPropagator::new(inner, self.propagator.clone())
    }
}

/// A service that propagates trace context from incoming HTTP request headers to the current
/// opentelemetry context.
#[derive(Clone)]
pub struct HttpServerPropagator<S> {
    inner: S,
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl<S> HttpServerPropagator<S> {
    fn new(inner: S, propagator: Arc<dyn TextMapPropagator + Send + Sync>) -> Self {
        Self { inner, propagator }
    }
}

impl<B, S> tower::Service<http::Request<B>> for HttpServerPropagator<S>
where
    S: tower::Service<http::Request<B>>,
{
    type Error = S::Error;
    type Response = S::Response;
    type Future = WithContext<S::Future>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: http::Request<B>) -> Self::Future {
        let propagator = &*self.propagator;
        let cx = propagator.extract(&HeaderExtractor(req.headers()));

        // TODO(@goto-bus-stop): Should this actually be in the span?
        // I think it makes sense--another way to implement this function would be to return
        // boxed future that calls the `.inner` service internally, which would also have the
        // synchronous setup work be part of the span.
        let fut = {
            let _guard = cx.clone().attach();
            self.inner.call(req)
        };

        fut.with_context(cx)
    }
}

/// A service that propagates trace context from the current opentelemetry context to outgoing HTTP
/// request headers.
#[derive(Clone)]
pub struct HttpClientPropagator<S> {
    inner: S,
    propagator: Arc<dyn TextMapPropagator + Send + Sync>,
}

impl<S> HttpClientPropagator<S> {
    fn new(inner: S, propagator: Arc<dyn TextMapPropagator + Send + Sync>) -> Self {
        Self { inner, propagator }
    }
}

impl<B, S> tower::Service<http::Request<B>> for HttpClientPropagator<S>
where
    S: tower::Service<http::Request<B>>,
{
    type Error = S::Error;
    type Response = S::Response;
    type Future = S::Future;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut req: http::Request<B>) -> Self::Future {
        let propagator = &*self.propagator;
        propagator.inject(&mut HeaderInjector(req.headers_mut()));

        self.inner.call(req)
    }
}

#[cfg(test)]
mod tests {
    use crate::Telemetry;
    use apollo_opentelemetry_test::TelemetryContext;
    use apollo_opentelemetry_test::assert_spans_snapshot;
    use http::Request;
    use http::Response;
    use http::header;
    use opentelemetry::Context;
    use opentelemetry::trace::FutureExt;
    use opentelemetry::trace::SpanBuilder;
    use opentelemetry::trace::TraceContextExt as _;
    use opentelemetry::trace::Tracer as _;
    use opentelemetry::trace::WithContext;
    use tower::ServiceBuilder;
    use tower::ServiceExt as _;
    use tower_test::mock;

    struct SpanService<S> {
        inner: S,
    }
    impl<R, S> tower::Service<R> for SpanService<S>
    where
        S: tower::Service<R>,
    {
        type Error = S::Error;
        type Response = S::Response;
        type Future = WithContext<S::Future>;

        fn poll_ready(
            &mut self,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Result<(), Self::Error>> {
            self.inner.poll_ready(cx)
        }

        fn call(&mut self, req: R) -> Self::Future {
            let span = opentelemetry::global::tracer("apollo-opentelemetry").build(
                SpanBuilder::from_name("http_request")
                    .with_kind(opentelemetry::trace::SpanKind::Server),
            );
            let cx = Context::current_with_span(span);

            let fut = {
                let _guard = cx.clone().attach();
                self.inner.call(req)
            };

            fut.with_context(cx)
        }
    }

    struct SubrequestService<S> {
        inner: S,
    }
    impl<R, S> tower::Service<R> for SubrequestService<S>
    where
        S: tower::Service<http::Request<()>>,
    {
        type Error = S::Error;
        type Response = S::Response;
        type Future = S::Future;

        fn poll_ready(
            &mut self,
            cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Result<(), Self::Error>> {
            self.inner.poll_ready(cx)
        }

        fn call(&mut self, _req: R) -> Self::Future {
            let subrequest = Request::builder()
                .header(header::AUTHORIZATION, "API fakeapikey")
                .body(())
                .unwrap();

            self.inner.call(subrequest)
        }
    }

    #[tokio::test]
    async fn propagates_trace_context() {
        let context = TelemetryContext::new();

        // FIXME(@goto-bus-stop): Actually these are supposed to be objects, not strings?
        let config = apollo_configuration::parse_yaml(
            indoc::indoc! {r#"
                propagator:
                  composite:
                    - tracecontext
                    - baggage
            "#},
            &Default::default(),
        )
        .unwrap();
        let telemetry = Telemetry::builder(config).build().unwrap();

        const TRACEPARENT_VALUE: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

        let (mock_service, mut handle) = mock::pair::<Request<()>, Response<&'static str>>();
        let handle_task = tokio::spawn(async move {
            let (request, send_response) = handle.next_request().await.expect("service not called");

            assert_eq!(
                request
                    .headers()
                    .get(header::AUTHORIZATION)
                    .and_then(|value| value.to_str().ok()),
                Some("API fakeapikey"),
                "should actually receive the subrequest"
            );

            let actual_trace_id = request
                .headers()
                .get("traceparent")
                .expect("request should have a propagated traceparent header")
                .to_str()
                .unwrap()
                .split('-')
                .nth(1)
                .unwrap();
            let expected_trace_id = TRACEPARENT_VALUE.split('-').nth(1).unwrap();

            assert_eq!(
                actual_trace_id, expected_trace_id,
                "should have the propagated traceparent header"
            );

            send_response.send_response(Response::new("ok"));
        });

        let service = ServiceBuilder::new()
            .layer(telemetry.http_server_propagator())
            .layer_fn(|service| SpanService { inner: service })
            .layer_fn(|service| SubrequestService { inner: service })
            .layer(telemetry.http_client_propagator())
            .service(mock_service);

        let req = http::Request::builder()
            .header("traceparent", TRACEPARENT_VALUE)
            .body(())
            .unwrap();
        let response = service.oneshot(req).await.expect("should receive response");
        // TODO(@goto-bus-stop): Should we propagate any trace headers to the response as well?
        drop(response);

        handle_task.await.unwrap();

        // FIXME(@goto-bus-stop): I expected to see a span here but it's not there
        assert_spans_snapshot!(context, @r#""#);
    }
}
