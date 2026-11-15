use axum::{
    routing::get,
    Json,
    Router,
};
use serde_json::json;

async fn hello() -> Json<serde_json::Value> {
    Json(json!({
        "info": "ok"
    }))
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/", get(hello));

    let listener = tokio::net::TcpListener::bind(
        "0.0.0.0:3000"
    )
    .await
    .unwrap();

    println!("Server running on port 3000");

    axum::serve(listener, app)
        .await
        .unwrap();
}