use axum::{
    Json,
    extract::{RawQuery, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::json;

use crate::{
    db,
    dto::auth::DiscordUserResponse,
    error::{AppError, AppResult},
    extractors::{bearer::BearerToken, current_user::CurrentUser},
    python::python_str,
    routes::query_param,
    services::{auth as auth_service, discord, settings as setting_service},
    state::AppState,
};

fn redirect(location: String) -> Response {
    (StatusCode::FOUND, [(header::LOCATION, location)]).into_response()
}

pub async fn discord_login(State(state): State<AppState>) -> AppResult<Response> {
    if !state.config.discord_configured() {
        return Err(AppError::message(
            StatusCode::SERVICE_UNAVAILABLE,
            "Discord OAuth2 is not configured on the server.",
        ));
    }

    let oauth_state = auth_service::create_oauth_state(&state.db).await?;
    let location = auth_service::build_authorize_url(&state.config, &oauth_state);
    Ok(redirect(location))
}

async fn complete_oauth_flow(
    state: &AppState,
    code: &str,
) -> Result<String, auth_service::AuthFlowError> {
    let (discord_user, access_token) =
        discord::exchange_code(&state.config, &state.discord_http, code).await?;

    let guild_id = setting_service::get_discord_guild_id(&state.db).await?;
    let mut role_ids = Vec::new();
    let mut in_guild = false;

    if let Some(guild_id) = guild_id {
        let member =
            discord::fetch_guild_member(&state.discord_http, &access_token, &guild_id).await?;

        if let Some(member) = member {
            let Some(object) = member.as_object() else {
                return Err(auth_service::AuthFlowError::Message(
                    "Discord guild member response is not an object.".to_string(),
                ));
            };

            in_guild = true;

            if let Some(serde_json::Value::Array(roles)) = object.get("roles") {
                role_ids = roles.iter().map(python_str).collect();
            }
        }
    }

    let user =
        auth_service::upsert_user_from_discord(&state.db, &discord_user, &role_ids, in_guild)
            .await?;

    auth_service::create_user_session(&state.db, user.id, state.config.session_ttl_days).await
}

pub async fn discord_callback(
    State(state): State<AppState>,
    RawQuery(raw_query): RawQuery,
) -> AppResult<Response> {
    let raw_query = raw_query.as_deref();
    let error = query_param(raw_query, "error");
    let code = query_param(raw_query, "code");
    let oauth_state = query_param(raw_query, "state");

    if let Some(error) = error.filter(|error| !error.is_empty()) {
        return Ok(redirect(auth_service::frontend_redirect(
            &state.config,
            None,
            Some(&error),
        )));
    }

    let Some(code) = code.filter(|code| !code.is_empty()) else {
        return Ok(redirect(auth_service::frontend_redirect(
            &state.config,
            None,
            Some("missing_code"),
        )));
    };

    let Some(oauth_state) = oauth_state.filter(|state| !state.is_empty()) else {
        return Ok(redirect(auth_service::frontend_redirect(
            &state.config,
            None,
            Some("missing_code"),
        )));
    };

    let state_ok = auth_service::consume_oauth_state(&state.db, &oauth_state).await?;

    if !state_ok {
        return Ok(redirect(auth_service::frontend_redirect(
            &state.config,
            None,
            Some("invalid_state"),
        )));
    }

    match complete_oauth_flow(&state, &code).await {
        Ok(token) => Ok(redirect(auth_service::frontend_redirect(
            &state.config,
            Some(&token),
            None,
        ))),
        Err(error) => {
            tracing::warn!(error = %error, "Discord OAuth callback failed");
            Ok(redirect(auth_service::frontend_redirect(
                &state.config,
                None,
                Some("oauth_failed"),
            )))
        }
    }
}

pub async fn me(
    State(state): State<AppState>,
    user: CurrentUser,
) -> AppResult<Json<DiscordUserResponse>> {
    let response =
        auth_service::build_user_response(&state.db, &user.0, state.config.download_daily_limit)
            .await?;

    Ok(Json(response))
}

pub async fn logout(
    State(state): State<AppState>,
    BearerToken(token): BearerToken,
) -> AppResult<Json<serde_json::Value>> {
    db::sessions::delete(&state.db, &token).await?;
    Ok(Json(json!({ "detail": "Logged out." })))
}
