use crate::response::ApiError;
use axum::{
    extract::{FromRequestParts, Path},
    http::request::Parts,
};

pub struct SnowflakePath(pub i64);

impl<S: Send + Sync> FromRequestParts<S> for SnowflakePath {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path(value) = Path::<i64>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::BadRequest("Invalid snowflake ID"))?;

        if value <= 0 {
            return Err(ApiError::BadRequest("Invalid snowflake ID"));
        }

        Ok(Self(value))
    }
}

pub struct MemberRolePath {
    pub user_id: i64,
    pub role_id: i64,
}

impl<S: Send + Sync> FromRequestParts<S> for MemberRolePath {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path((user_id, role_id)) =
            Path::<(i64, i64)>::from_request_parts(parts, state)
                .await
                .map_err(|_| ApiError::BadRequest("Invalid member or role ID"))?;

        if user_id <= 0 || role_id <= 0 {
            return Err(ApiError::BadRequest("Invalid member or role ID"));
        }

        Ok(Self { user_id, role_id })
    }
}

pub struct NetworkPath(pub i64, pub String);

impl<S: Send + Sync> FromRequestParts<S> for NetworkPath {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path((id, name)) = Path::<(i64, String)>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::BadRequest("Invalid vNode or network resource name"))?;
        if id <= 0 {
            return Err(ApiError::BadRequest("Invalid snowflake ID"));
        }
        Ok(Self(id, name))
    }
}
