use sqlx::PgPool;

use crate::{
    db::{self, models::User},
    services::settings,
};

pub async fn downloads_remaining(
    pool: &PgPool,
    user: &User,
    fallback: i64,
) -> Result<i64, sqlx::Error> {
    let limit = settings::daily_limit_for_user(pool, user, fallback).await?;
    let used = db::downloads::count_today(pool, user.id).await?;
    Ok((limit - used).max(0))
}

pub async fn quota_exceeded(
    pool: &PgPool,
    user: &User,
    fallback: i64,
) -> Result<bool, sqlx::Error> {
    let limit = settings::daily_limit_for_user(pool, user, fallback).await?;
    let used = db::downloads::count_today(pool, user.id).await?;
    Ok(used >= limit)
}

pub async fn record_download(
    pool: &PgPool,
    user_id: i32,
    app_id: i128,
    source: &str,
) -> Result<(), sqlx::Error> {
    // Kolom `app_id` bertipe int4. Python membiarkan insert gagal (dan hanya
    // di-log) bila nilainya di luar jangkauan; tiru perilaku itu.
    let Ok(app_id) = i32::try_from(app_id) else {
        return Err(sqlx::Error::Protocol(
            "app_id out of range for integer column".to_string(),
        ));
    };

    db::downloads::insert(pool, user_id, app_id, source).await
}
