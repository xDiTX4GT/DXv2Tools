use axum::{routing::get, Json, Router};
use serde_json::json;

pub async fn hello() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "checks": {
            "backend": "ok",
            "database": "ok",
        },
        "timestamp": "KeVlar",
    }))
}

/// Router bersama untuk server lokal (`examples/dev-server.rs`) dan
/// Vercel Function (`api/index.rs`).
pub fn app() -> Router {
    Router::new().route("/", get(hello))
}
