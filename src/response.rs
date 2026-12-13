use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Serialize)]
pub struct ApiResponse<T> {
    code: &'static str,
    #[serde(serialize_with = "serialize_status")]
    status: StatusCode,
    data: T,
}

fn serialize_status<S: serde::Serializer>(
    status: &StatusCode,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_u16(status.as_u16())
}

impl<T: Serialize> ApiResponse<T> {
    pub fn ok(data: T) -> Self {
        Self {
            code: "(๑>◡<๑)",
            status: StatusCode::OK,
            data,
        }
    }
}

impl<T: Serialize> IntoResponse for ApiResponse<T> {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

pub enum ApiError {
    Unavailable,
    NotFound,
    MethodNotAllowed,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                "(－_－) zzZ",
                "Service unavailable",
            ),
            Self::NotFound => (StatusCode::NOT_FOUND, "(・_・ヾ)", "Route not found"),
            Self::MethodNotAllowed => (
                StatusCode::METHOD_NOT_ALLOWED,
                "(¬_¬)",
                "Method not allowed",
            ),
        };
        #[derive(Serialize)]
        struct ErrorData {
            message: &'static str,
        }
        ApiResponse {
            code,
            status,
            data: ErrorData { message },
        }
        .into_response()
    }
}
