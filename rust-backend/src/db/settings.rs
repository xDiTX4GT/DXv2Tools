use chrono::Utc;
use sqlx::PgPool;

use super::models::AppSetting;

pub async fn get(pool: &PgPool, key: &str) -> Result<Option<AppSetting>, sqlx::Error> {
    sqlx::query_as::<_, AppSetting>(
        "SELECT key, value, updated_at FROM app_settings WHERE key = $1 LIMIT 1",
    )
    .bind(key)
    .fetch_optional(pool)
    .await
}

/// INSERT/UPDATE atomik. `updated_at` selalu diisi eksplisit, karena schema
/// lama tidak punya default dari database.
pub async fn set(pool: &PgPool, key: &str, value: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO app_settings (key, value, updated_at) VALUES ($1, $2, $3) \
         ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, \
         updated_at = EXCLUDED.updated_at",
    )
    .bind(key)
    .bind(value)
    .bind(Utc::now())
    .execute(pool)
    .await?;
    Ok(())
}

/// Setter authorization: string kosong dianggap tidak dikonfigurasi.
pub async fn get_non_empty(pool: &PgPool, key: &str) -> Result<Option<String>, sqlx::Error> {
    Ok(get(pool, key)
        .await?
        .and_then(|setting| (!setting.value.is_empty()).then_some(setting.value)))
}
