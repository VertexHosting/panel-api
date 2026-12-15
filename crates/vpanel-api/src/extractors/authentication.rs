use crate::{response::ApiError, services::sessions::Principal, state::AppState};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};

pub struct Authenticated(pub Principal);

impl FromRequestParts<AppState> for Authenticated {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(principal) = parts.extensions.get::<Principal>() {
            return Ok(Self(principal.clone()));
        }

        let token = if let Some(authorization) = parts.headers.get(header::AUTHORIZATION) {
            let authorization = authorization.to_str().map_err(|_| ApiError::Unauthorized)?;
            let (scheme, token) = authorization
                .split_once(' ')
                .ok_or(ApiError::Unauthorized)?;
            if !scheme.eq_ignore_ascii_case("bearer") || token.contains(char::is_whitespace) {
                return Err(ApiError::Unauthorized);
            }
            token
        } else {
            parts
                .headers
                .get(header::COOKIE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| {
                    v.split(';')
                        .find_map(|p| p.trim().strip_prefix("vpanel_session="))
                })
                .ok_or(ApiError::Unauthorized)?
        };

        let principal = state.services.sessions.authenticate(token).await?;

        parts.extensions.insert(principal.clone());

        Ok(Self(principal))
    }
}
