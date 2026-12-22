use super::pagination::Pagination;
use crate::{response::ApiError, types::id::Snowflake};
use axum::{
    extract::{FromRequestParts, Query},
    http::request::Parts,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VNodeQueryParams {
    before: Option<String>,
    limit: Option<i64>,
    location_id: Option<Snowflake>,
    maintenance_mode: Option<bool>,
}

pub struct VNodeQuery {
    pub pagination: Pagination,
    pub location_id: Option<i64>,
    pub maintenance_mode: Option<bool>,
}

impl<S: Send + Sync> FromRequestParts<S> for VNodeQuery {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(input) = Query::<VNodeQueryParams>::from_request_parts(parts, state)
            .await
            .map_err(|_| {
                ApiError::BadRequest("Invalid vNode query; IDs must be positive decimal strings")
            })?;

        let pagination = Pagination::new(input.before.as_deref(), input.limit)?;

        Ok(Self {
            pagination,
            location_id: input.location_id.map(|id| id.0),
            maintenance_mode: input.maintenance_mode,
        })
    }
}
