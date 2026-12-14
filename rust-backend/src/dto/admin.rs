use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct AdminLoginResponse {
    pub api_key: String,
    pub username: String,
}

#[derive(Debug, Serialize)]
pub struct DashboardHealth {
    pub status: String,
    pub backend: String,
    pub database: String,
}

#[derive(Debug, Serialize)]
pub struct DashboardResponse {
    pub total_users: i64,
    pub downloads_today: i64,
    pub unique_games_today: i64,
    pub total_downloads: i64,
    pub health: DashboardHealth,
    pub generated_at: String,
}

#[derive(Debug, Serialize)]
pub struct AdminUser {
    pub id: i32,
    pub discord_id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar_url: Option<String>,
    pub roles: Vec<String>,
    pub role_names: Vec<String>,
    pub in_guild: bool,
    pub downloads_today: i64,
    pub daily_limit: i64,
    pub downloads_remaining: i64,
    pub last_login_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SourceSettings {
    pub hubcap_api_key: String,
    pub hubcap_cookie: String,
    pub ryuu_cookie: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscordRoleLimitSetting {
    pub role_id: String,
    pub role_name: String,
    pub daily_limit: i64,
}

#[derive(Debug, Serialize)]
pub struct DiscordSettings {
    pub guild_id: String,
    pub default_daily_limit: i64,
    pub role_limits: Vec<DiscordRoleLimitSetting>,
}

#[derive(Debug, Serialize)]
pub struct RyuuUsage {
    pub count: i64,
    pub limit: i64,
    pub remaining: i64,
    pub reset_in_seconds: i64,
}
