use axum::{extract::FromRequestParts, http::request::Parts};

use crate::error::AppError;

pub const DEPOT_KEY_HEADER: &str = "manifesthub2-depot-apikey";

pub struct DepotApiKey(pub String);

impl FromRequestParts<crate::state::AppState> for DepotApiKey {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        _state: &crate::state::AppState,
    ) -> Result<Self, Self::Rejection> {
        let api_key = crate::validation::required_header(&parts.headers, DEPOT_KEY_HEADER)?;

        Ok(Self(api_key))
    }
}
