use crate::config::PropagatorConfig;

#[derive(Debug, Clone)]
pub(crate) struct HttpServerPropagatorLayer {
    config: PropagatorConfig,
}

impl HttpServerPropagatorLayer {
    pub(crate) fn new(config: PropagatorConfig) -> Self {
        Self { config }
    }
}

impl<S> tower::Layer<S> for HttpServerPropagatorLayer {
    type Service = HttpServerPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpServerPropagator::new(inner)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HttpClientPropagatorLayer {
    config: PropagatorConfig,
}

impl HttpClientPropagatorLayer {
    pub(crate) fn new(config: PropagatorConfig) -> Self {
        Self { config }
    }
}

impl<S> tower::Layer<S> for HttpClientPropagatorLayer {
    type Service = HttpClientPropagator<S>;

    fn layer(&self, inner: S) -> Self::Service {
        HttpClientPropagator::new(inner)
    }
}

/// A service that propagates trace context from incoming HTTP request headers to the opentelemetry
/// context.
pub struct HttpServerPropagator<S> {
    inner: S,
}

impl<S> HttpServerPropagator<S> {
    fn new(inner: S) -> Self {
        Self { inner }
    }
}

impl<R, S> tower::Service<R> for HttpServerPropagator<S>
where
    S: tower::Service<R>,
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

    fn call(&mut self, req: R) -> Self::Future {
        self.inner.call(req)
    }
}

/// A service that propagates trace context from the opentelemetry context to outgoing HTTP request
/// headers.
pub struct HttpClientPropagator<S> {
    inner: S,
}

impl<S> HttpClientPropagator<S> {
    fn new(inner: S) -> Self {
        Self { inner }
    }
}

impl<R, S> tower::Service<R> for HttpClientPropagator<S>
where
    S: tower::Service<R>,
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

    fn call(&mut self, req: R) -> Self::Future {
        self.inner.call(req)
    }
}

#[cfg(test)]
mod tests {
    use crate::Telemetry;
    use http::header;
    use http::Request;
    use http::Response;
    use tower::ServiceBuilder;
    use tower::ServiceExt as _;
    use tower_test::mock;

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
        let config = apollo_configuration::parse_yaml("{}", &Default::default()).unwrap();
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
            assert_eq!(
                request
                    .headers()
                    .get("traceparent")
                    .and_then(|value| value.to_str().ok()),
                Some(TRACEPARENT_VALUE),
                "should have the propagated traceparent header"
            );

            send_response.send_response(Response::new("ok"));
        });

        let service = ServiceBuilder::new()
            .layer(telemetry.http_server_propagator())
            .layer_fn(|service| SubrequestService { inner: service })
            .layer(telemetry.http_client_propagator())
            .service(mock_service);

        let req = http::Request::builder()
            .header("traceparent", TRACEPARENT_VALUE)
            .body(())
            .unwrap();
        let _response = service.oneshot(req).await.expect("should receive response");
        // TODO(@goto-bus-stop): Should I assert here that the response also has tracing headers?

        handle_task.await.unwrap();
    }
}
