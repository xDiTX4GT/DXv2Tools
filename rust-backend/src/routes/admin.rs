use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde_json::{Value, json};
use std::collections::HashSet;

use crate::{
    db::{self, settings as db_settings},
    dto::admin::{
        AdminLoginResponse, AdminUser, DashboardHealth, DashboardResponse, DiscordRoleLimitSetting,
        DiscordSettings, RyuuUsage, SourceSettings,
    },
    error::{AppError, AppResult, validation_item},
    extractors::admin_key::{self, AdminKey},
    middleware::rate_limit::OptionalConnectInfo,
    python::{python_int_or_zero, python_isoformat},
    routes::{admin_body, collect_auth, collect_validation, parse_path_int},
    services::{admin as admin_service, authorization, hubcap, settings as setting_service},
    state::AppState,
    validation,
};

pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    connect: OptionalConnectInfo,
    body: Bytes,
) -> AppResult<Json<AdminLoginResponse>> {
    let value = validation::parse_body(&headers, &body)?;
    let object = validation::as_object(&value)?;
    let username = validation::required_string(object, "username")?;
    let password = validation::required_string(object, "password")?;

    state.login_limiter.enforce(
        &headers,
        crate::middleware::rate_limit::connect_ref(&connect),
    )?;

    if !admin_service::verify_credentials(&state.config, &username, &password) {
        return Err(AppError::message(
            StatusCode::UNAUTHORIZED,
            "Incorrect username or password.",
        ));
    }

    let api_key = state.config.admin_api_key.clone().ok_or_else(|| {
        AppError::internal("ADMIN_API_KEY is not configured, response validation failed")
    })?;

    Ok(Json(AdminLoginResponse { api_key, username }))
}

pub async fn dashboard(
    State(state): State<AppState>,
    _: AdminKey,
) -> AppResult<Json<DashboardResponse>> {
    let database_ok = db::ping(&state.db).await;

    let total_users = db::users::count_all(&state.db).await?;
    let downloads_today = db::downloads::count_today_all(&state.db).await?;
    let unique_games_today = db::downloads::count_distinct_games_today(&state.db).await?;
    let total_downloads = db::downloads::count_all(&state.db).await?;

    Ok(Json(DashboardResponse {
        total_users,
        downloads_today,
        unique_games_today,
        total_downloads,
        health: DashboardHealth {
            status: if database_ok { "ok" } else { "error" }.to_string(),
            backend: "ok".to_string(),
            database: if database_ok { "ok" } else { "error" }.to_string(),
        },
        generated_at: python_isoformat(chrono::Utc::now()),
    }))
}

pub async fn list_users(
    State(state): State<AppState>,
    _: AdminKey,
) -> AppResult<Json<Vec<AdminUser>>> {
    let role_settings =
        admin_service::load_role_settings(&state.db, state.config.download_daily_limit).await?;
    let counts = db::downloads::counts_by_user_today(&state.db).await?;
    let users = db::users::list_ordered_by_last_login(&state.db).await?;

    let response = users
        .iter()
        .map(|user| {
            admin_service::serialize_user(user, *counts.get(&user.id).unwrap_or(&0), &role_settings)
        })
        .collect();

    Ok(Json(response))
}

pub async fn reset_user_downloads(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
) -> AppResult<Json<Value>> {
    let mut errors = Vec::new();
    collect_auth(&mut errors, admin_key::check(&state, &headers))?;
    let user_id = collect_validation(&mut errors, parse_path_int(&user_id, "user_id"));

    if !errors.is_empty() {
        return Err(AppError::validation(errors));
    }

    let user_id = user_id.expect("user_id parsed when no validation errors");

    // Nilai di luar int4 tidak mungkin ada di tabel (Python: query tidak
    // menemukan baris -> 404).
    let Ok(user_id) = i32::try_from(user_id) else {
        return Err(AppError::message(StatusCode::NOT_FOUND, "User not found."));
    };

    let Some(user) = db::users::find_by_id(&state.db, user_id).await? else {
        return Err(AppError::message(StatusCode::NOT_FOUND, "User not found."));
    };

    let deleted = db::downloads::delete_today_for_user(&state.db, user_id).await?;
    let role_settings =
        admin_service::load_role_settings(&state.db, state.config.download_daily_limit).await?;
    let serialized = admin_service::serialize_user(&user, 0, &role_settings);

    Ok(Json(json!({ "reset": deleted, "user": serialized })))
}

async fn source_settings(state: &AppState) -> AppResult<SourceSettings> {
    Ok(SourceSettings {
        hubcap_api_key: authorization::get_hubcap_api_key(&state.db)
            .await?
            .unwrap_or_default(),
        hubcap_cookie: authorization::get_hubcap_cookie(&state.db)
            .await?
            .unwrap_or_default(),
        ryuu_cookie: authorization::get_ryuu2_cookie(&state.db)
            .await?
            .unwrap_or_default(),
    })
}

pub async fn get_source_settings(
    State(state): State<AppState>,
    _: AdminKey,
) -> AppResult<Json<SourceSettings>> {
    Ok(Json(source_settings(&state).await?))
}

pub async fn update_source_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<SourceSettings>> {
    let body = validation::parse_body_staged(&headers, &body)?;
    let (api_key, hubcap_cookie, ryuu_cookie) = admin_body(&state, &headers, body, |value| {
        let object = validation::as_object(&value)?;
        let mut errors = Vec::new();
        let api_key = collect_validation(
            &mut errors,
            validation::optional_string(object, "hubcap_api_key"),
        );
        let hubcap_cookie = collect_validation(
            &mut errors,
            validation::optional_string(object, "hubcap_cookie"),
        );
        let ryuu_cookie = collect_validation(
            &mut errors,
            validation::optional_string(object, "ryuu_cookie"),
        );

        if !errors.is_empty() {
            return Err(AppError::validation(errors));
        }

        Ok((
            api_key.expect("hubcap_api_key validated"),
            hubcap_cookie.expect("hubcap_cookie validated"),
            ryuu_cookie.expect("ryuu_cookie validated"),
        ))
    })?;

    if let Some(api_key) = api_key {
        db_settings::set(&state.db, "hubcap_api_key", api_key.trim()).await?;
    }

    if let Some(cookie) = hubcap_cookie {
        db_settings::set(&state.db, "hubcap_cookie", cookie.trim()).await?;
    }

    if let Some(cookie) = ryuu_cookie {
        db_settings::set(&state.db, "ryuu2_cookie", cookie.trim()).await?;
    }

    Ok(Json(source_settings(&state).await?))
}

pub async fn read_discord_settings(
    State(state): State<AppState>,
    _: AdminKey,
) -> AppResult<Json<DiscordSettings>> {
    Ok(Json(
        setting_service::get_discord_settings(&state.db, state.config.download_daily_limit).await?,
    ))
}

struct ValidRoleLimit {
    role_id: String,
    role_name: Option<String>,
    daily_limit: i64,
}

fn validate_role_limits(items: &[Value]) -> AppResult<Vec<ValidRoleLimit>> {
    let mut validated = Vec::with_capacity(items.len());
    let mut errors = Vec::new();

    for (index, item) in items.iter().enumerate() {
        let Some(object) = item.as_object() else {
            errors.push(validation_item(
                "model_attributes_type",
                json!(["body", "role_limits", index]),
                "Input should be a valid dictionary or object to extract fields from",
                item.clone(),
            ));
            continue;
        };

        let loc = |field: &str| json!(["body", "role_limits", index, field]);

        let role_id = collect_validation(
            &mut errors,
            validation::required_string_at(object, "role_id", loc("role_id")),
        );
        let role_name = collect_validation(
            &mut errors,
            validation::optional_string_at(object, "role_name", loc("role_name")),
        );
        let daily_limit = collect_validation(
            &mut errors,
            validation::required_int_ge_zero(object, "daily_limit", loc("daily_limit")),
        );

        if let (Some(role_id), Some(role_name), Some(daily_limit)) =
            (role_id, role_name, daily_limit)
        {
            validated.push(ValidRoleLimit {
                role_id,
                role_name,
                daily_limit,
            });
        }
    }

    if !errors.is_empty() {
        return Err(AppError::validation(errors));
    }

    Ok(validated)
}

pub async fn update_discord_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<Json<DiscordSettings>> {
    let body = validation::parse_body_staged(&headers, &body)?;
    let (guild_id, default_daily_limit, validated_roles) =
        admin_body(&state, &headers, body, |value| {
            let object = validation::as_object(&value)?;
            let mut errors = Vec::new();

            let guild_id =
                collect_validation(&mut errors, validation::optional_string(object, "guild_id"));
            let default_daily_limit = collect_validation(
                &mut errors,
                validation::required_int_ge_zero(
                    object,
                    "default_daily_limit",
                    json!(["body", "default_daily_limit"]),
                ),
            );
            let role_items = collect_validation(
                &mut errors,
                validation::optional_list(object, "role_limits"),
            );
            let roles = role_items
                .and_then(|items| collect_validation(&mut errors, validate_role_limits(&items)));

            if !errors.is_empty() {
                return Err(AppError::validation(errors));
            }

            Ok((
                guild_id.expect("guild_id validated"),
                default_daily_limit.expect("default_daily_limit validated"),
                roles.expect("role_limits validated"),
            ))
        })?;

    let mut role_limits = Vec::with_capacity(validated_roles.len());
    let mut seen = HashSet::new();

    for role in validated_roles {
        let role_id = role.role_id.trim().to_string();

        if role_id.is_empty() || !seen.insert(role_id.clone()) {
            continue;
        }

        role_limits.push(DiscordRoleLimitSetting {
            role_id,
            role_name: role.role_name.unwrap_or_default().trim().to_string(),
            daily_limit: role.daily_limit,
        });
    }

    db_settings::set(
        &state.db,
        "discord_guild_id",
        guild_id.unwrap_or_default().trim(),
    )
    .await?;
    db_settings::set(
        &state.db,
        "discord_default_daily_limit",
        &default_daily_limit.to_string(),
    )
    .await?;
    db_settings::set(
        &state.db,
        "discord_role_limits",
        &serde_json::to_string(&role_limits)?,
    )
    .await?;

    Ok(Json(
        setting_service::get_discord_settings(&state.db, state.config.download_daily_limit).await?,
    ))
}

pub async fn hubcap_usage(State(state): State<AppState>, _: AdminKey) -> AppResult<Json<Value>> {
    let Some(api_key) = authorization::get_hubcap_api_key(&state.db).await? else {
        return Err(AppError::message(
            StatusCode::BAD_REQUEST,
            "Hubcap API key is not configured.",
        ));
    };

    let response = hubcap::user_stats(&state.api_http, &api_key)
        .await
        .map_err(|error| {
            AppError::message(
                StatusCode::BAD_GATEWAY,
                format!("Failed to connect to upstream API: {error}"),
            )
        })?;

    let status = response.status();

    if status.as_u16() < 400 {
        let value: Value = response.json().await.map_err(AppError::internal)?;
        return Ok(Json(value));
    }

    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(AppError::message(
            StatusCode::BAD_GATEWAY,
            "The Hubcap API key is invalid or has expired. Update the API key in the Settings page.",
        ));
    }

    let bytes = response.bytes().await.map_err(AppError::internal)?;
    let detail = if bytes.is_empty() {
        Value::String(String::new())
    } else {
        serde_json::from_slice::<Value>(&bytes).map_err(AppError::internal)?
    };

    Err(AppError::upstream_status(status.as_u16(), detail))
}

pub async fn ryuu_usage(State(state): State<AppState>, _: AdminKey) -> AppResult<Json<RyuuUsage>> {
    let response = hubcap::ryuu_usage(&state.api_http)
        .await
        .map_err(|_| AppError::message(StatusCode::BAD_GATEWAY, "Failed to fetch Ryuu2 usage."))?;

    if response.status().as_u16() >= 400 {
        return Err(AppError::message(
            StatusCode::BAD_GATEWAY,
            "Failed to fetch Ryuu2 usage.",
        ));
    }

    let value: Value = response
        .json()
        .await
        .map_err(|_| AppError::message(StatusCode::BAD_GATEWAY, "Failed to fetch Ryuu2 usage."))?;

    let Some(object) = value.as_object() else {
        return Err(AppError::internal(
            "Ryuu2 usage response is not a JSON object",
        ));
    };

    let count = python_int_or_zero(object.get("count").unwrap_or(&Value::Null))
        .ok_or_else(|| AppError::internal("Ryuu2 usage count is not numeric"))?;
    let reset_in_seconds =
        python_int_or_zero(object.get("reset_in_seconds").unwrap_or(&Value::Null))
            .ok_or_else(|| AppError::internal("Ryuu2 reset_in_seconds is not numeric"))?;

    Ok(Json(RyuuUsage {
        count,
        limit: crate::config::RYUU2_USAGE_LIMIT,
        remaining: (crate::config::RYUU2_USAGE_LIMIT - count).max(0),
        reset_in_seconds,
    }))
}
