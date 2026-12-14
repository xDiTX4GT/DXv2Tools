use axum::{extract::FromRequestParts, http::request::Parts};

use crate::{
    db::{models::User, sessions},
    error::AppError,
    extractors::bearer::BearerToken,
    state::AppState,
};

pub struct CurrentUser(pub User);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let BearerToken(token) = BearerToken::from_request_parts(parts, state).await?;

        let user = sessions::find_valid_user(&state.db, &token)
            .await
            .map_err(AppError::internal)?;

        match user {
            Some(user) => Ok(Self(user)),
            None => Err(AppError::unauthorized_bearer(
                "Session is invalid or expired. Please login again.",
            )),
        }
    }
}
