//! Konfigurasi runtime dan konstanta upstream.
//!
//! Nilai dibaca dari environment (production) dan, bila ada, dari `.env`
//! (hanya untuk development lokal). Kontrak env mengikuti backend FastAPI.

use std::env;

pub const DISCORD_AUTHORIZE_URL: &str = "https://discord.com/oauth2/authorize";
pub const DISCORD_TOKEN_URL: &str = "https://discord.com/api/oauth2/token";
pub const DISCORD_USER_URL: &str = "https://discord.com/api/users/@me";
pub const DISCORD_MEMBER_URL: &str = "https://discord.com/api/users/@me/guilds/{guild_id}/member";

pub const HUBCAP_API: &str = "https://hubcapmanifest.com/api/v1";
pub const HUBCAP_USER_STATS_URL: &str = "https://hubcapmanifest.com/api/v1/user/stats";
pub const HUBCAP_LIBRARY_STATS_URL: &str = "https://hubcapmanifest.com/api/library-stats";
pub const HUBCAP_LIBRARY_STATS_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36";

pub const RYUU2_REFERER: &str = "https://generator.ryuu.lol";
pub const RYUU2_USAGE_URL: &str =
    "https://generator.ryuu.lol/api/download_count/1191376767169085453";
pub const RYUU2_USAGE_LIMIT: i64 = 50;

pub const HUBCAP_MANIFEST_API: &str = "https://hubcapmanifest.com/api/v1/manifest/{app_id}";
pub const RYUU_MANIFEST_API: &str =
    "https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest";
pub const MANIFESTHUB2_MANIFEST_API: &str =
    "https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}";
pub const MANIFESTHUB2_DEPOT_API: &str = "https://api.manifesthub2.filegear-sg.me/manifest?apikey={manifesthub2_depot_apikey}&depotid={depot_id}&manifestid={manifest_id}";

pub const OAUTH_STATE_TTL_MINUTES: i64 = 10;

/// Default UA httpx, dipakai agar upstream melihat header yang sama dengan
/// backend Python (hanya library-stats yang override dengan UA Chrome).
pub const HTTPX_USER_AGENT: &str = "python-httpx/0.29.0";

/// Konfigurasi yang tidak berubah selama satu instance hidup.
#[derive(Clone, Debug)]
pub struct Config {
    pub allowed_origins: Vec<String>,
    pub database_url: String,
    pub admin_api_key: Option<String>,
    pub admin_username: Option<String>,
    pub admin_password: Option<String>,
    pub discord_client_id: String,
    pub discord_client_secret: String,
    pub discord_redirect_uri: String,
    pub frontend_url: String,
    pub download_daily_limit: i64,
    pub session_ttl_days: i64,
}

impl Config {
    /// Muat konfigurasi dari environment. `.env` hanya dimuat bila tersedia
    /// (tidak pernah di-commit, dan production memakai secret manager).
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
            panic!("DATABASE_URL is required to start the Rust backend");
        });

        Self {
            allowed_origins: parse_allowed_origins(
                &env::var("ALLOWED_ORIGINS").unwrap_or_default(),
            ),
            database_url: normalize_database_url(&database_url),
            admin_api_key: env_optional("ADMIN_API_KEY"),
            admin_username: env_optional("ADMIN_USERNAME"),
            admin_password: env_optional("ADMIN_PASSWORD"),
            discord_client_id: env::var("DISCORD_CLIENT_ID").unwrap_or_default(),
            discord_client_secret: env::var("DISCORD_CLIENT_SECRET").unwrap_or_default(),
            discord_redirect_uri: env::var("DISCORD_REDIRECT_URI").unwrap_or_default(),
            frontend_url: env::var("FRONTEND_URL")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
            download_daily_limit: int_env("DOWNLOAD_DAILY_LIMIT", 3),
            session_ttl_days: int_env("SESSION_TTL_DAYS", 7),
        }
    }

    pub fn discord_configured(&self) -> bool {
        !self.discord_client_id.is_empty()
            && !self.discord_client_secret.is_empty()
            && !self.discord_redirect_uri.is_empty()
    }
}

fn env_optional(name: &str) -> Option<String> {
    env::var(name).ok()
}

fn parse_allowed_origins(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// `_int_env` FastAPI: nilai kosong / non-integer jatuh ke default.
fn int_env(name: &str, default: i64) -> i64 {
    match env::var(name) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .replace('_', "")
            .parse::<i64>()
            .unwrap_or(default),
        _ => default,
    }
}

/// SQLAlchemy memakai `postgresql+psycopg2://...`; SQLx hanya menerima
/// `postgres://` / `postgresql://`. Parameter khusus SQLAlchemy dibuang.
pub fn normalize_database_url(raw: &str) -> String {
    let raw = raw.trim();

    let (scheme, rest) = match raw.split_once("://") {
        Some(parts) => parts,
        None => return raw.to_string(),
    };

    let scheme = if scheme.starts_with("postgres") {
        "postgresql"
    } else {
        scheme
    };

    let mut normalized = format!("{scheme}://{rest}");

    if let Some((base, query)) = normalized.split_once('?') {
        let kept: Vec<&str> = query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .filter(|pair| {
                let key = pair.split('=').next().unwrap_or("");
                !key.eq_ignore_ascii_case("pgbouncer")
            })
            .collect();

        normalized = if kept.is_empty() {
            base.to_string()
        } else {
            format!("{base}?{}", kept.join("&"))
        };
    }

    normalized
}

#[cfg(test)]
mod tests {
    use super::normalize_database_url;

    #[test]
    fn strips_psycopg2_dialect() {
        assert_eq!(
            normalize_database_url("postgresql+psycopg2://u:p@host:5432/db"),
            "postgresql://u:p@host:5432/db"
        );
    }

    #[test]
    fn drops_pgbouncer_param() {
        assert_eq!(
            normalize_database_url("postgres://u:p@host/db?pgbouncer=true&sslmode=require"),
            "postgresql://u:p@host/db?sslmode=require"
        );
    }
}
