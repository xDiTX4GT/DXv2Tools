use chrono::{DateTime, Utc};
use sqlx::PgPool;

use super::models::User;

const USER_COLUMNS: &str = "id, discord_id, username, global_name, email, avatar, roles, \
                            in_guild, created_at, last_login_at";

pub async fn find_by_id(pool: &PgPool, user_id: i32) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(&format!("SELECT {USER_COLUMNS} FROM users WHERE id = $1"))
        .bind(user_id)
        .fetch_optional(pool)
        .await
}

pub async fn find_by_discord_id(
    pool: &PgPool,
    discord_id: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(&format!(
        "SELECT {USER_COLUMNS} FROM users WHERE discord_id = $1"
    ))
    .bind(discord_id)
    .fetch_optional(pool)
    .await
}

pub async fn list_ordered_by_last_login(pool: &PgPool) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as::<_, User>(&format!(
        "SELECT {USER_COLUMNS} FROM users ORDER BY last_login_at DESC"
    ))
    .fetch_all(pool)
    .await
}

pub async fn count_all(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
}

pub struct UpsertUser<'a> {
    pub discord_id: &'a str,
    pub username: &'a str,
    pub global_name: Option<&'a str>,
    pub email: Option<&'a str>,
    pub avatar: Option<&'a str>,
    pub roles_json: &'a str,
    pub in_guild: bool,
}

/// Cari berdasarkan `discord_id`, lalu insert/update. Semantik sama dengan
/// `upsert_user` Python: `created_at` tidak berubah saat update.
pub async fn upsert(pool: &PgPool, data: UpsertUser<'_>) -> Result<User, sqlx::Error> {
    let mut tx = pool.begin().await?;
    let existing = sqlx::query_as::<_, User>(&format!(
        "SELECT {USER_COLUMNS} FROM users WHERE discord_id = $1"
    ))
    .bind(data.discord_id)
    .fetch_optional(&mut *tx)
    .await?;

    let now: DateTime<Utc> = Utc::now();

    let user = if let Some(existing) = existing {
        sqlx::query_as::<_, User>(&format!(
            "UPDATE users SET username = $2, global_name = $3, email = $4, avatar = $5, \
             roles = $6, in_guild = $7, last_login_at = $8 WHERE id = $1 \
             RETURNING {USER_COLUMNS}"
        ))
        .bind(existing.id)
        .bind(data.username)
        .bind(data.global_name)
        .bind(data.email)
        .bind(data.avatar)
        .bind(data.roles_json)
        .bind(data.in_guild)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?
    } else {
        sqlx::query_as::<_, User>(&format!(
            "INSERT INTO users (discord_id, username, global_name, email, avatar, roles, \
             in_guild, created_at, last_login_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
             RETURNING {USER_COLUMNS}"
        ))
        .bind(data.discord_id)
        .bind(data.username)
        .bind(data.global_name)
        .bind(data.email)
        .bind(data.avatar)
        .bind(data.roles_json)
        .bind(data.in_guild)
        .bind(now)
        .bind(now)
        .fetch_one(&mut *tx)
        .await?
    };

    tx.commit().await?;
    Ok(user)
}
