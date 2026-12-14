use axum::{
    Json,
    extract::State,
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    db,
    dto::api::{HealthChecks, HealthResponse},
    python::python_isoformat,
    state::AppState,
};

pub async fn root() -> Json<serde_json::Value> {
    Json(json!({ "info": "OK" }))
}

pub async fn health(State(state): State<AppState>) -> Response {
    let database_ok = db::ping(&state.db).await;

    let payload = HealthResponse {
        status: if database_ok { "ok" } else { "error" }.to_string(),
        checks: HealthChecks {
            backend: "ok".to_string(),
            database: if database_ok { "ok" } else { "error" }.to_string(),
        },
        timestamp: python_isoformat(chrono::Utc::now()),
    };

    let status = if database_ok {
        axum::http::StatusCode::OK
    } else {
        axum::http::StatusCode::SERVICE_UNAVAILABLE
    };

    (status, Json(payload)).into_response()
}
