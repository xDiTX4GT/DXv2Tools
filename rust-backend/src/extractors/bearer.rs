use axum::{extract::FromRequestParts, http::request::Parts};

use crate::{error::AppError, state::AppState};

pub struct BearerToken(pub String);

impl FromRequestParts<AppState> for BearerToken {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let authorization = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());

        let Some(authorization) = authorization else {
            return Err(AppError::unauthorized_bearer(
                "Login with Discord is required.",
            ));
        };

        if !authorization.to_lowercase().starts_with("bearer ") {
            return Err(AppError::unauthorized_bearer(
                "Login with Discord is required.",
            ));
        }

        let token = authorization
            .split_once(' ')
            .map(|(_, token)| token.trim())
            .unwrap_or_default();

        if token.is_empty() {
            return Err(AppError::unauthorized_bearer(
                "Login with Discord is required.",
            ));
        }

        Ok(Self(token.to_string()))
    }
}
