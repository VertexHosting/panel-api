use super::authentication::Authenticated;
use crate::{response::ApiError, services::access::Actor, state::AppState};
use axum::{extract::FromRequestParts, http::request::Parts};

pub struct Member(pub Actor);

pub struct Require<const BIT: u16> {
    pub actor: Actor,
}

impl FromRequestParts<AppState> for Member {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(actor) = parts.extensions.get::<Actor>() {
            return Ok(Self(actor.clone()));
        }

        let Authenticated(login) = Authenticated::from_request_parts(parts, state).await?;
        let actor = state.services.access.authenticate_actor(&login).await?;

        parts.extensions.insert(actor.clone());

        Ok(Self(actor))
    }
}

impl<const BIT: u16> FromRequestParts<AppState> for Require<BIT> {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Member(actor) = Member::from_request_parts(parts, state).await?;
        actor.require_bit(BIT)?;

        Ok(Self { actor })
    }
}
