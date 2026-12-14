use sqlx::PgPool;

use crate::{
    db::{self, models::User, settings as db_settings},
    dto::admin::DiscordRoleLimitSetting,
    python::{python_int, python_str, python_truthy},
};

pub const DISCORD_GUILD_ID_KEY: &str = "discord_guild_id";
pub const DISCORD_ROLE_LIMITS_KEY: &str = "discord_role_limits";
pub const DISCORD_DEFAULT_LIMIT_KEY: &str = "discord_default_daily_limit";

fn parse_int_or(value: Option<&serde_json::Value>, default: i64) -> i64 {
    value.and_then(python_int).unwrap_or(default)
}

pub async fn get_discord_guild_id(pool: &PgPool) -> Result<Option<String>, sqlx::Error> {
    Ok(db_settings::get(pool, DISCORD_GUILD_ID_KEY)
        .await?
        .and_then(|setting| {
            if setting.value.is_empty() {
                None
            } else {
                let trimmed = setting.value.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
        }))
}

pub async fn get_default_daily_limit(pool: &PgPool, fallback: i64) -> Result<i64, sqlx::Error> {
    match db_settings::get(pool, DISCORD_DEFAULT_LIMIT_KEY).await? {
        Some(setting) if !setting.value.is_empty() => {
            Ok(python_int(&serde_json::Value::String(setting.value))
                .unwrap_or(fallback)
                .max(0))
        }
        // Tanpa setting, Python mengembalikan nilai env apa adanya (tanpa clamp).
        _ => Ok(fallback),
    }
}

pub async fn get_discord_role_limits(
    pool: &PgPool,
) -> Result<Vec<DiscordRoleLimitSetting>, sqlx::Error> {
    let Some(setting) = db_settings::get(pool, DISCORD_ROLE_LIMITS_KEY).await? else {
        return Ok(Vec::new());
    };

    Ok(parse_role_limits(&setting.value))
}

/// Parse isi setting `discord_role_limits` dengan aturan Python: item invalid
/// dilewati, `role_id` di-strip dan dideduplikasi sambil mempertahankan urutan.
pub fn parse_role_limits(raw: &str) -> Vec<DiscordRoleLimitSetting> {
    if raw.is_empty() {
        return Vec::new();
    }

    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(raw) else {
        return Vec::new();
    };

    let mut role_limits = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for item in items {
        let serde_json::Value::Object(item) = item else {
            continue;
        };

        let role_id_value = item.get("role_id");
        let role_id = role_id_value
            .filter(|value| python_truthy(value))
            .map(python_str)
            .unwrap_or_default()
            .trim()
            .to_string();

        if role_id.is_empty() || seen.contains(&role_id) {
            continue;
        }

        let limit = parse_int_or(item.get("daily_limit"), -1);
        if limit < 0 {
            continue;
        }

        seen.insert(role_id.clone());

        let role_name = item
            .get("role_name")
            .filter(|value| python_truthy(value))
            .map(python_str)
            .unwrap_or_default()
            .trim()
            .to_string();

        role_limits.push(DiscordRoleLimitSetting {
            role_id,
            role_name,
            daily_limit: limit,
        });
    }

    role_limits
}

/// Parse `users.roles` (JSON array) dengan dedupe dan urutan dipertahankan.
pub fn get_user_role_ids(user: &User) -> Vec<String> {
    let Some(raw) = user.roles.as_deref() else {
        return Vec::new();
    };

    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };

    let mut role_ids: Vec<String> = Vec::new();

    for item in items {
        let role_id = python_str(&item).trim().to_string();
        if !role_id.is_empty() && !role_ids.contains(&role_id) {
            role_ids.push(role_id);
        }
    }

    role_ids
}

/// Jika beberapa role cocok, limit tertinggi yang dipakai.
pub fn daily_limit_for_role_ids(
    role_ids: &[String],
    role_limits: &[DiscordRoleLimitSetting],
    default_limit: i64,
) -> i64 {
    let matched = role_ids
        .iter()
        .filter_map(|role_id| {
            role_limits
                .iter()
                .find(|limit| &limit.role_id == role_id)
                .map(|limit| limit.daily_limit)
        })
        .max();

    matched.unwrap_or(default_limit)
}

pub async fn daily_limit_for_user(
    pool: &PgPool,
    user: &User,
    fallback: i64,
) -> Result<i64, sqlx::Error> {
    let role_limits = get_discord_role_limits(pool).await?;
    let default_limit = get_default_daily_limit(pool, fallback).await?;

    Ok(daily_limit_for_role_ids(
        &get_user_role_ids(user),
        &role_limits,
        default_limit,
    ))
}

pub async fn get_discord_settings(
    pool: &PgPool,
    fallback: i64,
) -> Result<crate::dto::admin::DiscordSettings, sqlx::Error> {
    Ok(crate::dto::admin::DiscordSettings {
        guild_id: get_discord_guild_id(pool).await?.unwrap_or_default(),
        default_daily_limit: get_default_daily_limit(pool, fallback).await?,
        role_limits: get_discord_role_limits(pool).await?,
    })
}

pub async fn count_downloads_today(pool: &PgPool, user_id: i32) -> Result<i64, sqlx::Error> {
    db::downloads::count_today(pool, user_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn user_with_roles(roles: Option<&str>) -> User {
        User {
            id: 1,
            discord_id: "1".to_string(),
            username: "user".to_string(),
            global_name: None,
            email: None,
            avatar: None,
            roles: roles.map(ToOwned::to_owned),
            in_guild: false,
            created_at: Utc::now(),
            last_login_at: None,
        }
    }

    #[test]
    fn user_role_ids_dedupe_preserving_order() {
        let user = user_with_roles(Some(r#"["2","1","2"," ","3"]"#));
        assert_eq!(get_user_role_ids(&user), vec!["2", "1", "3"]);
    }

    #[test]
    fn user_role_ids_handles_invalid_json() {
        assert!(get_user_role_ids(&user_with_roles(Some("not-json"))).is_empty());
        assert!(get_user_role_ids(&user_with_roles(None)).is_empty());
    }

    #[test]
    fn invalid_role_limit_does_not_shadow_later_duplicate() {
        let limits = parse_role_limits(
            r#"[
                {"role_id":"1","daily_limit":-5},
                {"role_id":"1","role_name":"VIP","daily_limit":10},
                {"role_id":"1","daily_limit":20}
            ]"#,
        );

        assert_eq!(limits.len(), 1);
        assert_eq!(limits[0].daily_limit, 10);
        assert_eq!(limits[0].role_name, "VIP");
    }

    #[test]
    fn highest_matching_role_limit_wins() {
        let limits = vec![
            DiscordRoleLimitSetting {
                role_id: "1".to_string(),
                role_name: "VIP".to_string(),
                daily_limit: 10,
            },
            DiscordRoleLimitSetting {
                role_id: "2".to_string(),
                role_name: "Booster".to_string(),
                daily_limit: 20,
            },
        ];

        assert_eq!(
            daily_limit_for_role_ids(&["1".into(), "2".into()], &limits, 3),
            20
        );
        assert_eq!(daily_limit_for_role_ids(&["9".into()], &limits, 3), 3);
    }
}
