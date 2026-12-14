use chrono::{DateTime, Utc};
use sqlx::PgPool;

use super::{models::User, users};

pub async fn create(
    pool: &PgPool,
    token: &str,
    user_id: i32,
    expires_at: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO user_sessions (token, user_id, created_at, expires_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(token)
    .bind(user_id)
    .bind(Utc::now())
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Cari session yang masih valid. Session kedaluwarsa dihapus saat dipakai
/// (lazy cleanup, sama seperti backend Python).
pub async fn find_valid_user(pool: &PgPool, token: &str) -> Result<Option<User>, sqlx::Error> {
    let session = sqlx::query_as::<_, (DateTime<Utc>, i32)>(
        "SELECT expires_at, user_id FROM user_sessions WHERE token = $1",
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;

    let Some((expires_at, user_id)) = session else {
        return Ok(None);
    };

    if expires_at < Utc::now() {
        sqlx::query("DELETE FROM user_sessions WHERE token = $1")
            .bind(token)
            .execute(pool)
            .await?;
        return Ok(None);
    }

    users::find_by_id(pool, user_id).await
}

pub async fn delete(pool: &PgPool, token: &str) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_sessions WHERE token = $1")
        .bind(token)
        .execute(pool)
        .await?;
    Ok(())
}
