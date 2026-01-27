//! Tower middleware layer for JWT authentication.

use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use http::{Request, Response};
use pin_project_lite::pin_project;
use tower::{BoxError, Layer, Service};

use super::{AuthError, extract_bearer_token, validate_jwt};

/// Tower layer that validates JWT tokens before passing requests downstream.
///
/// If an Authorization header is present, the JWT is validated. Invalid tokens
/// result in an error that can be caught by `apollo_errors::tower_http::ErrorLayer`.
/// Requests without an Authorization header are passed through (anonymous access).
#[derive(Clone)]
pub(crate) struct AuthLayer {
    secret: Arc<str>,
}

impl AuthLayer {
    /// Creates a new auth layer with the given JWT secret.
    pub fn new(secret: impl Into<Arc<str>>) -> Self {
        Self {
            secret: secret.into(),
        }
    }
}

impl<S> Layer<S> for AuthLayer {
    type Service = AuthService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        AuthService {
            inner,
            secret: self.secret.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct AuthService<S> {
    inner: S,
    secret: Arc<str>,
}

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for AuthService<S>
where
    S: Service<Request<ReqBody>, Response = Response<ResBody>>,
    S::Error: Into<BoxError>,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = AuthFuture<S::Future>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx).map_err(Into::into)
    }

    fn call(&mut self, request: Request<ReqBody>) -> Self::Future {
        if let Some(auth_header) = request
            .headers()
            .get(http::header::AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            && let Err(err) = validate_auth(auth_header, &self.secret)
        {
            tracing::warn!(error = %err, "JWT validation failed at middleware");
            return AuthFuture {
                inner: None,
                error: Some(err),
            };
        }

        AuthFuture {
            inner: Some(self.inner.call(request)),
            error: None,
        }
    }
}

fn validate_auth(auth_header: &str, secret: &str) -> Result<(), AuthError> {
    let token = extract_bearer_token(auth_header)?;
    validate_jwt(token, secret)?;
    Ok(())
}

pin_project! {
    #[project = AuthFutureProj]
    pub(crate) struct AuthFuture<F> {
        #[pin]
        inner: Option<F>,
        error: Option<AuthError>,
    }
}

impl<F, Res, E> std::future::Future for AuthFuture<F>
where
    F: std::future::Future<Output = Result<Res, E>>,
    E: Into<BoxError>,
{
    type Output = Result<Res, BoxError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let this = self.project();

        if let Some(err) = this.error.take() {
            return Poll::Ready(Err(Box::new(err)));
        }

        match this.inner.as_pin_mut() {
            Some(fut) => fut.poll(cx).map_err(Into::into),
            None => panic!("AuthFuture polled after completion"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use http::{Request, Response, StatusCode};
    use std::convert::Infallible;
    use tower::{Service, ServiceExt};

    const TEST_SECRET: &str = "test-secret-key";

    /// A simple service that always returns 200 OK
    #[derive(Clone)]
    struct OkService;

    impl Service<Request<()>> for OkService {
        type Response = Response<&'static str>;
        type Error = Infallible;
        type Future = std::future::Ready<Result<Self::Response, Self::Error>>;

        fn poll_ready(&mut self, _cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
            Poll::Ready(Ok(()))
        }

        fn call(&mut self, _req: Request<()>) -> Self::Future {
            std::future::ready(Ok(Response::builder()
                .status(StatusCode::OK)
                .body("ok")
                .unwrap()))
        }
    }

    fn create_valid_jwt() -> String {
        use jsonwebtoken::{EncodingKey, Header, encode};
        use serde::Serialize;

        #[derive(Serialize)]
        struct Claims {
            sub: String,
            exp: u64,
        }

        encode(
            &Header::default(),
            &Claims {
                sub: "test".to_string(),
                exp: u64::MAX,
            },
            &EncodingKey::from_secret(TEST_SECRET.as_bytes()),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn allows_request_without_auth_header() {
        let layer = AuthLayer::new(TEST_SECRET);
        let mut service = layer.layer(OkService);

        let request = Request::builder().body(()).unwrap();

        let response = service.ready().await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn allows_request_with_valid_jwt() {
        let layer = AuthLayer::new(TEST_SECRET);
        let mut service = layer.layer(OkService);

        let token = create_valid_jwt();
        let request = Request::builder()
            .header("Authorization", format!("Bearer {token}"))
            .body(())
            .unwrap();

        let response = service.ready().await.unwrap().call(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn rejects_invalid_jwt() {
        let layer = AuthLayer::new(TEST_SECRET);
        let mut service = layer.layer(OkService);

        let request = Request::builder()
            .header("Authorization", "Bearer invalid.jwt.token")
            .body(())
            .unwrap();

        let result = service.ready().await.unwrap().call(request).await;
        assert!(result.is_err(), "should reject invalid JWT");
    }

    #[tokio::test]
    async fn rejects_wrong_secret() {
        let layer = AuthLayer::new("different-secret");
        let mut service = layer.layer(OkService);

        let token = create_valid_jwt(); // Created with TEST_SECRET
        let request = Request::builder()
            .header("Authorization", format!("Bearer {token}"))
            .body(())
            .unwrap();

        let result = service.ready().await.unwrap().call(request).await;
        assert!(
            result.is_err(),
            "should reject JWT signed with wrong secret"
        );
    }

    #[tokio::test]
    async fn rejects_malformed_auth_header() {
        let layer = AuthLayer::new(TEST_SECRET);
        let mut service = layer.layer(OkService);

        let request = Request::builder()
            .header("Authorization", "NotBearer token")
            .body(())
            .unwrap();

        let result = service.ready().await.unwrap().call(request).await;
        assert!(result.is_err(), "should reject malformed auth header");
    }

    #[test]
    fn validate_auth_with_valid_token() {
        let token = create_valid_jwt();
        let header = format!("Bearer {token}");
        assert!(validate_auth(&header, TEST_SECRET).is_ok());
    }

    #[test]
    fn validate_auth_with_invalid_token() {
        assert!(validate_auth("Bearer invalid", TEST_SECRET).is_err());
    }
}
