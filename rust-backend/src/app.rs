use std::time::Duration;

use axum::{
    Router,
    http::{HeaderValue, Method, StatusCode},
    routing::{get, post},
};
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};

use crate::{
    API_PREFIX,
    config::Config,
    error::AppError,
    routes::{admin, api, auth, root},
    state::AppState,
};

async fn not_found() -> AppError {
    AppError::message(StatusCode::NOT_FOUND, "Not Found")
}

async fn method_not_allowed() -> AppError {
    AppError::message(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed")
}

pub fn app() -> Router {
    build(AppState::new(Config::from_env()))
}

/// Router bersama untuk server lokal dan Vercel Function.
///
/// Endpoint mirror backend FastAPI berada di `/rust-api/api/...`. Prefix
/// `/rust-api` dimiliki service Rust di `vercel.json`, sehingga tidak
/// bertabrakan dengan `/api/*` milik FastAPI.
pub fn build(state: AppState) -> Router {
    let api_routes = Router::new()
        .route("/health", get(root::health))
        .route("/status/{app_id}", get(api::status))
        .route("/manifest/{app_id}", get(api::manifest))
        .route("/depot/{depot_id}/{manifest_id}", get(api::depot))
        .route("/library-stats", get(api::library_stats))
        .nest("/admin", admin_routes())
        .nest("/auth", auth_routes());

    let prefixed = Router::new()
        .route("/", get(root::root))
        // Alias lama yang sudah dipakai smoke test `/rust-api/health`.
        .route("/health", get(root::health))
        .nest("/api", api_routes)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .with_state(state.clone());

    Router::new()
        .route("/", get(root::root))
        .route("/rust-api/", get(root::root))
        .nest(API_PREFIX, prefixed)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(cors_layer(&state.config))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

fn admin_routes() -> Router<AppState> {
    Router::new()
        .route("/login", post(admin::login))
        .route("/dashboard", get(admin::dashboard))
        .route("/users", get(admin::list_users))
        .route(
            "/users/{user_id}/reset-downloads",
            post(admin::reset_user_downloads),
        )
        .route(
            "/settings/source",
            get(admin::get_source_settings).put(admin::update_source_settings),
        )
        .route(
            "/settings/discord",
            get(admin::read_discord_settings).put(admin::update_discord_settings),
        )
        .route("/hubcap/usage", get(admin::hubcap_usage))
        .route("/ryuu/usage", get(admin::ryuu_usage))
}

fn auth_routes() -> Router<AppState> {
    Router::new()
        .route("/discord/login", get(auth::discord_login))
        .route("/discord/callback", get(auth::discord_callback))
        .route("/me", get(auth::me))
        .route("/logout", post(auth::logout))
}

fn cors_layer(config: &Config) -> CorsLayer {
    // Starlette mengembalikan daftar method eksplisit (termasuk `QUERY` di
    // versi yang dipakai backend Python), max-age 600, dan menggemakan
    // `Access-Control-Request-Headers` (allow_headers=["*"]).
    let layer = CorsLayer::new()
        .allow_methods([
            Method::DELETE,
            Method::GET,
            Method::HEAD,
            Method::OPTIONS,
            Method::PATCH,
            Method::POST,
            Method::PUT,
            Method::from_bytes(b"QUERY").expect("QUERY is a valid HTTP method token"),
        ])
        .allow_headers(tower_http::cors::AllowHeaders::mirror_request())
        .max_age(Duration::from_secs(600));

    if config.allowed_origins.is_empty() {
        // ALLOWED_ORIGINS kosong -> wildcard tanpa credentials.
        layer.allow_origin(Any)
    } else {
        let origins: Vec<HeaderValue> = config
            .allowed_origins
            .iter()
            .filter_map(|origin| origin.parse::<HeaderValue>().ok())
            .collect();

        layer.allow_origin(origins).allow_credentials(true)
    }
}
