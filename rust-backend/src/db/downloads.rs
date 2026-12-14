use chrono::Utc;
use sqlx::PgPool;
use std::collections::HashMap;

use super::day_start;

pub async fn count_today(pool: &PgPool, user_id: i32) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM download_records WHERE user_id = $1 AND created_at >= $2",
    )
    .bind(user_id)
    .bind(day_start())
    .fetch_one(pool)
    .await
}

pub async fn count_today_all(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM download_records WHERE created_at >= $1")
        .bind(day_start())
        .fetch_one(pool)
        .await
}

pub async fn count_distinct_games_today(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(DISTINCT app_id) FROM download_records WHERE created_at >= $1",
    )
    .bind(day_start())
    .fetch_one(pool)
    .await
}

pub async fn count_all(pool: &PgPool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM download_records")
        .fetch_one(pool)
        .await
}

pub async fn counts_by_user_today(pool: &PgPool) -> Result<HashMap<i32, i64>, sqlx::Error> {
    let rows = sqlx::query_as::<_, (i32, i64)>(
        "SELECT user_id, COUNT(id) FROM download_records \
         WHERE created_at >= $1 GROUP BY user_id",
    )
    .bind(day_start())
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().collect())
}

pub async fn insert(
    pool: &PgPool,
    user_id: i32,
    app_id: i32,
    source: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO download_records (user_id, app_id, source, created_at) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(user_id)
    .bind(app_id)
    .bind(source)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

/// Hapus hanya record hari ini untuk user tersebut.
pub async fn delete_today_for_user(pool: &PgPool, user_id: i32) -> Result<u64, sqlx::Error> {
    let result =
        sqlx::query("DELETE FROM download_records WHERE user_id = $1 AND created_at >= $2")
            .bind(user_id)
            .bind(day_start())
            .execute(pool)
            .await?;

    Ok(result.rows_affected())
}
