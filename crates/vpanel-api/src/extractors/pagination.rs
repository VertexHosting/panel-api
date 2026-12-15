use crate::response::ApiError;
use axum::{
    extract::{FromRequestParts, Query},
    http::request::Parts,
};
use serde::Deserialize;

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 100;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    before: Option<String>,
    limit: Option<i64>,
}

pub struct Pagination {
    pub before: Option<i64>,
    pub limit: i64,
}

impl<S: Send + Sync> FromRequestParts<S> for Pagination {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Query(input) = Query::<Input>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::BadRequest("Invalid pagination query"))?;

        Self::new(input.before.as_deref(), input.limit)
    }
}

impl Pagination {
    pub fn new(before: Option<&str>, limit: Option<i64>) -> Result<Self, ApiError> {
        let before = before
            .map(str::parse::<i64>)
            .transpose()
            .map_err(|_| ApiError::BadRequest("before must be a positive snowflake ID"))?;

        if before.is_some_and(|id| id <= 0) {
            return Err(ApiError::BadRequest(
                "before must be a positive snowflake ID",
            ));
        }

        let limit = limit.unwrap_or(DEFAULT_LIMIT);

        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(ApiError::BadRequest("limit must be between 1 and 100"));
        }

        Ok(Self { before, limit })
    }
}
