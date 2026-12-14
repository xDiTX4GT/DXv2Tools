use std::{sync::Arc, time::Duration};

use reqwest::redirect::Policy;
use sqlx::PgPool;

use crate::{
    config::{Config, HTTPX_USER_AGENT},
    db,
    middleware::rate_limit::RateLimiter,
};

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: PgPool,
    /// OAuth/Discord: tanpa follow redirect, timeout 30 detik.
    pub discord_http: reqwest::Client,
    /// Hubcap status/library/usage + Ryuu usage: tanpa follow redirect, 30 detik.
    pub api_http: reqwest::Client,
    /// Manifest/depot: follow redirect, timeout baca 60 detik, tanpa
    /// decompression otomatis (body harus raw).
    pub stream_http: reqwest::Client,
    pub login_limiter: Arc<RateLimiter>,
    pub depot_limiter: Arc<RateLimiter>,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let db = db::connect_lazy(&config.database_url);

        Self {
            config: Arc::new(config),
            db,
            discord_http: build_client(30, Policy::none()),
            api_http: build_client(30, Policy::none()),
            stream_http: build_stream_client(60),
            login_limiter: Arc::new(RateLimiter::new(5, Duration::from_secs(60))),
            depot_limiter: Arc::new(RateLimiter::new(5, Duration::from_secs(60))),
        }
    }
}

fn build_client(timeout_seconds: u64, redirect: Policy) -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::USER_AGENT,
        reqwest::header::HeaderValue::from_static(HTTPX_USER_AGENT),
    );
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("*/*"),
    );

    reqwest::Client::builder()
        .default_headers(headers)
        .timeout(Duration::from_secs(timeout_seconds))
        .connect_timeout(Duration::from_secs(timeout_seconds))
        .read_timeout(Duration::from_secs(timeout_seconds))
        .redirect(redirect)
        .build()
        .expect("failed to build HTTP client")
}

fn build_stream_client(read_timeout_seconds: u64) -> reqwest::Client {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::USER_AGENT,
        reqwest::header::HeaderValue::from_static(HTTPX_USER_AGENT),
    );
    headers.insert(
        reqwest::header::ACCEPT,
        reqwest::header::HeaderValue::from_static("*/*"),
    );
    // httpx tanpa paket brotli/zstd mengirim `accept-encoding: gzip, deflate`.
    headers.insert(
        reqwest::header::ACCEPT_ENCODING,
        reqwest::header::HeaderValue::from_static("gzip, deflate"),
    );

    reqwest::Client::builder()
        .default_headers(headers)
        .gzip(false)
        .deflate(false)
        .connect_timeout(Duration::from_secs(read_timeout_seconds))
        .read_timeout(Duration::from_secs(read_timeout_seconds))
        .redirect(Policy::limited(20))
        .build()
        .expect("failed to build streaming HTTP client")
}
