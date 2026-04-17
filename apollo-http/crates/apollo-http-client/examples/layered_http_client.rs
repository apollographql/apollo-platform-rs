use apollo_http_client::HttpBody;
use apollo_http_client::HttpClient;
use http_body_util::BodyExt as _;
use std::time::Duration;
use tower::ServiceBuilder;
use tower::ServiceExt as _;
use tower_http::ServiceBuilderExt as _;

#[tokio::main(flavor = "multi_thread")]
async fn main() {
    let service = HttpClient::new(&Default::default()).expect("config is valid");

    let service = ServiceBuilder::new()
        .concurrency_limit(6)
        .timeout(Duration::from_secs(5))
        .follow_redirects()
        .service(service);

    let request = http::Request::get("https://apollographql.com/")
        .header("Host", "apollographql.com")
        .body(HttpBody::default())
        .expect("infallible");
    let response = service
        .oneshot(request)
        .await
        .expect("should get a response");
    if !response.status().is_success() {
        panic!("received {}", response.status());
    }

    let response = response
        .collect()
        .await
        .expect("should receive response")
        .to_bytes();
    let response = String::from_utf8_lossy(&response);

    let (_, title) = response.split_once("<title>").expect("missing <title>?");
    let (title, _) = title.split_once("</title>").expect("missing </title>?");

    println!("{title}");
}
