use reqwest::Client;

use crate::{
    config::{Config, DISCORD_MEMBER_URL, DISCORD_TOKEN_URL, DISCORD_USER_URL},
    python::{python_str, python_truthy},
    services::auth::AuthFlowError,
};

pub async fn exchange_code(
    config: &Config,
    http: &Client,
    code: &str,
) -> Result<(serde_json::Value, String), AuthFlowError> {
    let form = [
        ("client_id", config.discord_client_id.as_str()),
        ("client_secret", config.discord_client_secret.as_str()),
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", config.discord_redirect_uri.as_str()),
    ];

    let token_response = http
        .post(DISCORD_TOKEN_URL)
        .header(
            reqwest::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .form(&form)
        .send()
        .await
        .map_err(|error| AuthFlowError::Message(error.to_string()))?;

    if token_response.status().as_u16() != 200 {
        return Err(AuthFlowError::Message(
            "Failed to exchange Discord authorization code.".to_string(),
        ));
    }

    let token_json: serde_json::Value = token_response
        .json()
        .await
        .map_err(|error| AuthFlowError::Message(error.to_string()))?;

    let access_token = token_json
        .get("access_token")
        .filter(|value| python_truthy(value))
        .map(python_str)
        .ok_or_else(|| {
            AuthFlowError::Message("Discord did not return an access token.".to_string())
        })?;

    let user_response = http
        .get(DISCORD_USER_URL)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {access_token}"),
        )
        .send()
        .await
        .map_err(|error| AuthFlowError::Message(error.to_string()))?;

    if user_response.status().as_u16() != 200 {
        return Err(AuthFlowError::Message(
            "Failed to fetch Discord user profile.".to_string(),
        ));
    }

    let user_json: serde_json::Value = user_response
        .json()
        .await
        .map_err(|error| AuthFlowError::Message(error.to_string()))?;

    Ok((user_json, access_token))
}

pub async fn fetch_guild_member(
    http: &Client,
    access_token: &str,
    guild_id: &str,
) -> Result<Option<serde_json::Value>, AuthFlowError> {
    let url = DISCORD_MEMBER_URL.replace("{guild_id}", guild_id);

    let response = http
        .get(url)
        .header(
            reqwest::header::AUTHORIZATION,
            format!("Bearer {access_token}"),
        )
        .send()
        .await
        .map_err(|error| AuthFlowError::Message(error.to_string()))?;

    match response.status().as_u16() {
        404 => Ok(None),
        200 => response
            .json::<serde_json::Value>()
            .await
            .map(Some)
            .map_err(|error| AuthFlowError::Message(error.to_string())),
        _ => Err(AuthFlowError::Message(
            "Failed to fetch Discord guild membership.".to_string(),
        )),
    }
}
