use axum::{routing::get, Json, Router};
use serde_json::json;

/// Prefix publik untuk service Rust.
///
/// Nilai ini harus sama dengan rewrite `/rust-api/(.*)` di `vercel.json`.
/// Prefix khusus dipakai agar tidak bertabrakan dengan catch-all frontend
/// maupun route `/api/*` milik backend FastAPI.
pub const API_PREFIX: &str = "/rust-api";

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
///
/// Vercel meneruskan path asli ke Axum, jadi seluruh route didaftarkan
/// di bawah [`API_PREFIX`].
pub fn app() -> Router {
    Router::new().nest(
        API_PREFIX,
        Router::new()
            .route("/", get(hello))
            .route("/health", get(hello)),
    )
}
