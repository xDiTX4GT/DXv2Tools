use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct DiscordUserResponse {
    pub discord_id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar_url: Option<String>,
    pub downloads_today: i64,
    pub daily_limit: i64,
    pub downloads_remaining: i64,
}
