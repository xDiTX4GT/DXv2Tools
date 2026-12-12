use dxv2tools_backend_rust::app;
use tower::ServiceBuilder;
use vercel_runtime::{axum::VercelLayer, Error};

#[tokio::main]
async fn main() -> Result<(), Error> {
    // VercelLayer menjembatani request Vercel Function ke router Axum.
    let service = ServiceBuilder::new()
        .layer(VercelLayer::new())
        .service(app());

    vercel_runtime::run(service).await
}
