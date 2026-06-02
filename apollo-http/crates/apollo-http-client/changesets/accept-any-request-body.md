---
type: feat
description: HttpClient accepts any request body, not just BoxBody
---

`HttpClient` implements `Service<Request<B>>` for any body `B` whose data is
`Bytes` and whose error converts to `BoxError`. Pass `Full<Bytes>`,
`StreamBody<S>`, or the output of a body-transforming Tower layer straight to
the client:

```rust
use bytes::Bytes;
use http_body_util::Full;
use tower::ServiceExt;

let req = http::Request::builder()
    .method("POST")
    .uri("https://api.example.com/")
    .body(Full::new(Bytes::from_static(b"payload")))
    .unwrap();

let _resp = client.oneshot(req).await?;
```

Call sites that wrapped their body in `.map_err(Into::into).boxed()` can drop it.
