use sqlx::PgPool;
use subtle::ConstantTimeEq;

use crate::{
    config::Config,
    db::models::User,
    dto::admin::AdminUser,
    python::python_isoformat,
    services::auth::avatar_url,
    services::settings::{
        daily_limit_for_role_ids, get_default_daily_limit, get_discord_role_limits,
        get_user_role_ids,
    },
};

const ADMIN_API_KEY_FALLBACK_USERNAME: &str = "admin";

/// `verify_admin_credentials`.
pub fn verify_credentials(config: &Config, username: &str, password: &str) -> bool {
    if let (Some(expected_username), Some(expected_password)) =
        (&config.admin_username, &config.admin_password)
    {
        let username_ok = constant_time_eq(username, expected_username);
        let password_ok = constant_time_eq(password, expected_password);
        return username_ok && password_ok;
    }

    let Some(api_key) = &config.admin_api_key else {
        return false;
    };

    username == ADMIN_API_KEY_FALLBACK_USERNAME && constant_time_eq(password, api_key)
}

pub fn constant_time_eq(left: &str, right: &str) -> bool {
    left.as_bytes().ct_eq(right.as_bytes()).into()
}

pub struct RoleSettings {
    pub role_limits: Vec<crate::dto::admin::DiscordRoleLimitSetting>,
    pub default_limit: i64,
    pub role_name_map: std::collections::HashMap<String, String>,
}

pub async fn load_role_settings(pool: &PgPool, fallback: i64) -> Result<RoleSettings, sqlx::Error> {
    let role_limits = get_discord_role_limits(pool).await?;
    let default_limit = get_default_daily_limit(pool, fallback).await?;
    let role_name_map = role_limits
        .iter()
        .filter(|limit| !limit.role_name.is_empty())
        .map(|limit| (limit.role_id.clone(), limit.role_name.clone()))
        .collect();

    Ok(RoleSettings {
        role_limits,
        default_limit,
        role_name_map,
    })
}

pub fn serialize_user(user: &User, downloads_today: i64, settings: &RoleSettings) -> AdminUser {
    let role_ids = get_user_role_ids(user);
    let daily_limit =
        daily_limit_for_role_ids(&role_ids, &settings.role_limits, settings.default_limit);
    let role_names = role_ids
        .iter()
        .map(|role_id| {
            settings
                .role_name_map
                .get(role_id)
                .cloned()
                .unwrap_or_else(|| role_id.clone())
        })
        .collect();

    AdminUser {
        id: user.id,
        discord_id: user.discord_id.clone(),
        username: user.username.clone(),
        global_name: user.global_name.clone(),
        avatar_url: avatar_url(user),
        roles: role_ids,
        role_names,
        in_guild: user.in_guild,
        downloads_today,
        daily_limit,
        downloads_remaining: (daily_limit - downloads_today).max(0),
        last_login_at: user.last_login_at.map(python_isoformat),
    }
}
