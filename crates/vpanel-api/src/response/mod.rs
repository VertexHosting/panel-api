pub mod codes;
mod error;

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

pub use self::error::ApiError;

#[derive(Serialize)]
pub struct ApiResponse<T> {
    code: &'static str,

    #[serde(serialize_with = "serialize_status")]
    status: StatusCode,

    data: T,
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self::new(StatusCode::OK, data)
    }

    pub fn created(data: T) -> Self {
        Self::new(StatusCode::CREATED, data)
    }

    pub fn accepted(data: T) -> Self {
        Self::new(StatusCode::ACCEPTED, data)
    }

    fn new(status: StatusCode, data: T) -> Self {
        Self {
            code: codes::for_status(status),
            status,
            data,
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

fn serialize_status<S: serde::Serializer>(
    status: &StatusCode,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_u16(status.as_u16())
}
