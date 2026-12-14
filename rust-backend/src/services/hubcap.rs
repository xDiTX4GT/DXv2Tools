use reqwest::{Client, Response};
use sqlx::PgPool;

use crate::{
    config::{
        HUBCAP_API, HUBCAP_LIBRARY_STATS_URL, HUBCAP_LIBRARY_STATS_USER_AGENT,
        HUBCAP_USER_STATS_URL, RYUU2_USAGE_URL,
    },
    services::authorization,
};

#[derive(Debug, thiserror::Error)]
pub enum HubcapError {
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Http(#[from] reqwest::Error),
}

/// `get_hubcap_game_status`. Bila key tidak dikonfigurasi, header menjadi
/// `Bearer None` (quirk lama yang dipertahankan).
pub async fn game_status(
    pool: &PgPool,
    http: &Client,
    app_id: i128,
) -> Result<Response, HubcapError> {
    let api_key = authorization::get_hubcap_api_key(pool).await?;
    let authorization_header = format!("Bearer {}", api_key.as_deref().unwrap_or("None"));

    let response = http
        .get(format!("{HUBCAP_API}/status/{app_id}"))
        .header(reqwest::header::AUTHORIZATION, authorization_header)
        .send()
        .await?;

    Ok(response)
}

/// `get_hubcap_library_stats`. Cookie kosong menjadi `Cookie: None`.
pub async fn library_stats(pool: &PgPool, http: &Client) -> Result<Response, HubcapError> {
    let cookie = authorization::get_hubcap_cookie(pool).await?;
    let cookie_header = cookie.as_deref().unwrap_or("None");

    let response = http
        .get(HUBCAP_LIBRARY_STATS_URL)
        .header(reqwest::header::USER_AGENT, HUBCAP_LIBRARY_STATS_USER_AGENT)
        .header(reqwest::header::COOKIE, cookie_header)
        .send()
        .await?;

    Ok(response)
}

pub async fn user_stats(http: &Client, api_key: &str) -> Result<Response, reqwest::Error> {
    http.get(HUBCAP_USER_STATS_URL)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
        .send()
        .await
}

pub async fn ryuu_usage(http: &Client) -> Result<Response, reqwest::Error> {
    http.get(RYUU2_USAGE_URL).send().await
}
