use sqlx::PgPool;

use crate::db::settings;

pub async fn get_hubcap_api_key(pool: &PgPool) -> Result<Option<String>, sqlx::Error> {
    settings::get_non_empty(pool, "hubcap_api_key").await
}

pub async fn get_hubcap_cookie(pool: &PgPool) -> Result<Option<String>, sqlx::Error> {
    settings::get_non_empty(pool, "hubcap_cookie").await
}

pub async fn get_ryuu2_cookie(pool: &PgPool) -> Result<Option<String>, sqlx::Error> {
    settings::get_non_empty(pool, "ryuu2_cookie").await
}
