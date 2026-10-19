use apollo_configuration::configuration;
use apollo_cors::CorsConfig;
use apollo_cors::CorsLayer;
use axum::Router;
use axum::routing::get;
use tokio::net::TcpListener;
use tower::ServiceBuilder;

#[configuration]
struct ServerConfig {
    #[config(required)]
    listen: String,
}

#[configuration]
struct Config {
    #[config(required)]
    server: ServerConfig,
    cors: CorsConfig,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let config: Config = apollo_configuration::ConfigParser::builder()
        .build()?
        .parse_yaml(
            r#"
        server:
            listen: 0.0.0.0:3001
        cors:
          policies:
            - allow_origins: [https://www.cors-app.com]
              allow_credentials: true
              allow_headers: [x-apollo-preflight]
    "#,
        )?;

    let listener = TcpListener::bind(config.server.listen).await?;

    // Build a service stack using platform layers and your own layers
    let stack = ServiceBuilder::new().layer(CorsLayer::new(config.cors));

    let app = Router::new().route("/call", get(async move || "hello world"));

    let app = app.layer(stack);

    axum::serve(listener, app).await?;

    Ok(())
}
