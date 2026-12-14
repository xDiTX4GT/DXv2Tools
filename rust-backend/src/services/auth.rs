use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Utc};
use rand::RngCore;
use sqlx::PgPool;
use url::form_urlencoded;

use crate::{
    config::{Config, DISCORD_AUTHORIZE_URL, OAUTH_STATE_TTL_MINUTES},
    db::{
        self,
        models::User,
        users::{self, UpsertUser},
    },
    dto::auth::DiscordUserResponse,
    python::{python_str, python_truthy},
};

#[derive(Debug, thiserror::Error)]
pub enum AuthFlowError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

fn random_token(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    rand::thread_rng().fill_bytes(&mut buffer);
    URL_SAFE_NO_PAD.encode(buffer)
}

pub fn build_authorize_url(config: &Config, state: &str) -> String {
    let params = [
        ("client_id", config.discord_client_id.as_str()),
        ("redirect_uri", config.discord_redirect_uri.as_str()),
        ("response_type", "code"),
        ("scope", "identify guilds.members.read"),
        ("state", state),
    ];

    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();

    format!("{DISCORD_AUTHORIZE_URL}?{query}")
}

pub async fn create_oauth_state(pool: &PgPool) -> Result<String, sqlx::Error> {
    let state = random_token(32);
    let now = Utc::now();

    sqlx::query("INSERT INTO oauth_states (state, created_at, expires_at) VALUES ($1, $2, $3)")
        .bind(&state)
        .bind(now)
        .bind(now + Duration::minutes(OAUTH_STATE_TTL_MINUTES))
        .execute(pool)
        .await?;

    Ok(state)
}

/// State sekali pakai. Record dihapus sebelum expiry diperiksa, sama seperti
/// `consume_oauth_state` Python.
pub async fn consume_oauth_state(pool: &PgPool, state: &str) -> Result<bool, sqlx::Error> {
    let expires_at = sqlx::query_scalar::<_, chrono::DateTime<Utc>>(
        "DELETE FROM oauth_states WHERE state = $1 RETURNING expires_at",
    )
    .bind(state)
    .fetch_optional(pool)
    .await?;

    Ok(expires_at.is_some_and(|expires_at| expires_at >= Utc::now()))
}

fn option_string(value: Option<&serde_json::Value>) -> Option<String> {
    let value = value?;

    if value.is_null() {
        None
    } else if let Some(value) = value.as_str() {
        Some(value.to_string())
    } else {
        Some(python_str(value))
    }
}

pub async fn upsert_user_from_discord(
    pool: &PgPool,
    discord_user: &serde_json::Value,
    role_ids: &[String],
    in_guild: bool,
) -> Result<User, AuthFlowError> {
    let discord_id = discord_user.get("id").map(python_str).unwrap_or_default();

    if discord_id.is_empty() {
        return Err(AuthFlowError::Message(
            "Discord user profile is missing an id.".to_string(),
        ));
    }

    let username = discord_user
        .get("username")
        .filter(|value| python_truthy(value))
        .map(python_str)
        .unwrap_or_else(|| "unknown".to_string());

    let global_name = option_string(discord_user.get("global_name"));
    let email = option_string(discord_user.get("email"));
    let avatar = option_string(discord_user.get("avatar"));

    let roles: std::collections::BTreeSet<String> = role_ids
        .iter()
        .map(|role_id| role_id.trim().to_string())
        .filter(|role_id| !role_id.is_empty())
        .collect();

    let roles_json = serde_json::to_string(&roles)?;

    let user = users::upsert(
        pool,
        UpsertUser {
            discord_id: &discord_id,
            username: &username,
            global_name: global_name.as_deref(),
            email: email.as_deref(),
            avatar: avatar.as_deref(),
            roles_json: &roles_json,
            in_guild,
        },
    )
    .await?;

    Ok(user)
}

pub async fn create_user_session(
    pool: &PgPool,
    user_id: i32,
    ttl_days: i64,
) -> Result<String, AuthFlowError> {
    let token = random_token(48);
    let expires_at = Utc::now() + Duration::days(ttl_days);
    db::sessions::create(pool, &token, user_id, expires_at).await?;
    Ok(token)
}

/// Sama dengan `avatar_url` Python: avatar eksplisit, atau index default
/// Discord berdasarkan bit shift `discord_id`.
pub fn avatar_url(user: &User) -> Option<String> {
    if let Some(avatar) = user.avatar.as_deref().filter(|avatar| !avatar.is_empty()) {
        return Some(format!(
            "https://cdn.discordapp.com/avatars/{}/{}.png?size=128",
            user.discord_id, avatar
        ));
    }

    let default_index = user
        .discord_id
        .trim()
        .replace('_', "")
        .parse::<i128>()
        .map(|discord_id| (discord_id >> 22).rem_euclid(6))
        .unwrap_or(0);

    Some(format!(
        "https://cdn.discordapp.com/embed/avatars/{default_index}.png"
    ))
}

pub async fn build_user_response(
    pool: &PgPool,
    user: &User,
    fallback: i64,
) -> Result<DiscordUserResponse, sqlx::Error> {
    let downloads_today = db::downloads::count_today(pool, user.id).await?;
    let daily_limit = crate::services::settings::daily_limit_for_user(pool, user, fallback).await?;

    Ok(DiscordUserResponse {
        discord_id: user.discord_id.clone(),
        username: user.username.clone(),
        global_name: user.global_name.clone(),
        avatar_url: avatar_url(user),
        downloads_today,
        downloads_remaining: (daily_limit - downloads_today).max(0),
        daily_limit,
    })
}

pub fn frontend_redirect(config: &Config, token: Option<&str>, error: Option<&str>) -> String {
    let base = config.frontend_url.trim_end_matches('/');
    let mut serializer = form_urlencoded::Serializer::new(String::new());
    serializer.append_pair("auth_callback", "1");

    if let Some(token) = token {
        serializer.append_pair("token", token);
    }

    if let Some(error) = error {
        serializer.append_pair("error", error);
    }

    format!("{base}/#{}", serializer.finish())
}
