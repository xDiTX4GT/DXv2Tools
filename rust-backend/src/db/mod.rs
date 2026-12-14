pub mod downloads;
pub mod models;
pub mod sessions;
pub mod settings;
pub mod users;

use chrono::{DateTime, Utc};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use std::{str::FromStr, time::Duration};

/// Buat pool tanpa koneksi saat startup (cold start Vercel tidak gagal bila
/// database sedang tidak reachable; `/api/health` yang melaporkannya).
pub fn connect_lazy(database_url: &str) -> PgPool {
    let options = PgConnectOptions::from_str(database_url).unwrap_or_else(|error| {
        panic!("invalid DATABASE_URL for SQLx: {error}");
    });

    PgPoolOptions::new()
        .max_connections(5)
        .min_connections(0)
        .acquire_timeout(Duration::from_secs(10))
        .idle_timeout(Duration::from_secs(300))
        .max_lifetime(Duration::from_secs(1800))
        .connect_lazy_with(options)
}

/// `SELECT 1` untuk health check. Error di-log tetapi tidak menghentikan app.
pub async fn ping(pool: &PgPool) -> bool {
    match sqlx::query_scalar::<_, i32>("SELECT 1")
        .fetch_one(pool)
        .await
    {
        Ok(_) => true,
        Err(error) => {
            tracing::error!(error = %error, "database health check failed");
            false
        }
    }
}

/// Awal hari UTC, sama dengan `datetime.now(timezone.utc).replace(hour=0, ...)`.
pub fn day_start() -> DateTime<Utc> {
    Utc::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .expect("midnight is always valid")
        .and_utc()
}
