use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, header::HeaderName, request::Parts},
};

use crate::{
    error::{AppError, AppResult, missing_header},
    services::admin::constant_time_eq,
    state::AppState,
};

pub const ADMIN_KEY_HEADER: &str = "x-api-key";

pub struct AdminKey;

/// Verifikasi header `x-api-key` tanpa extractor, dipakai handler yang perlu
/// menggabungkan error header dengan error path/body seperti FastAPI.
pub fn check(state: &AppState, headers: &HeaderMap) -> AppResult<()> {
    let name = HeaderName::from_static(ADMIN_KEY_HEADER);

    let api_key = headers
        .get(&name)
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned())
        .ok_or_else(|| missing_header(ADMIN_KEY_HEADER))?;

    let Some(expected) = state.config.admin_api_key.as_deref() else {
        return Err(AppError::unauthorized("Invalid API Key"));
    };

    if !constant_time_eq(&api_key, expected) {
        return Err(AppError::unauthorized("Invalid API Key"));
    }

    Ok(())
}

impl FromRequestParts<AppState> for AdminKey {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        check(state, &parts.headers)?;

        Ok(Self)
    }
}
