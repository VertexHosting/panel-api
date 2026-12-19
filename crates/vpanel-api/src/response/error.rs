use super::ApiResponse;
use crate::{
    security,
    services::{access, auth, context},
};
use axum::{
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

#[derive(Serialize)]
struct ErrorData {
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<&'static str>,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("{0}")]
    BadRequest(&'static str),

    #[error("{0}")]
    Blueprint(String),

    #[error("{0}")]
    Theme(String),

    #[error("Invalid email or password")]
    InvalidCredentials,

    #[error("Authentication required")]
    Unauthorized,

    #[error("{0}")]
    Forbidden(&'static str),

    #[error("Instance is suspended")]
    InstanceSuspended,

    #[error("{0}")]
    Conflict(&'static str),

    #[error("Too many attempts; retry later")]
    RateLimited,

    #[error("Request body is too large")]
    PayloadTooLarge,

    #[error("Internal server error")]
    Internal,

    #[error("{0}")]
    Node(crate::services::vnodes::transport::Failure),

    #[error("Service unavailable")]
    Unavailable,

    #[error("{0}")]
    ResourceNotFound(&'static str),

    #[error("Session not found")]
    SessionNotFound,

    #[error("Route not found")]
    NotFound,

    #[error("Method not allowed")]
    MethodNotAllowed,
}

impl ApiError {
    fn status(&self) -> StatusCode {
        match self {
            Self::BadRequest(_) | Self::Blueprint(_) | Self::Theme(_) => StatusCode::BAD_REQUEST,
            Self::Unauthorized | Self::InvalidCredentials => StatusCode::UNAUTHORIZED,
            Self::Forbidden(_) | Self::InstanceSuspended => StatusCode::FORBIDDEN,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::RateLimited => StatusCode::TOO_MANY_REQUESTS,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Node(
                crate::services::vnodes::transport::Failure::Timeout
                | crate::services::vnodes::transport::Failure::WriteTimeout,
            ) => StatusCode::GATEWAY_TIMEOUT,
            Self::Node(_) => StatusCode::BAD_GATEWAY,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::NotFound | Self::SessionNotFound | Self::ResourceNotFound(_) => {
                StatusCode::NOT_FOUND
            }
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
        }
    }
}

impl From<auth::Error> for ApiError {
    fn from(error: auth::Error) -> Self {
        match error {
            auth::Error::Access(error) => error.into(),
            auth::Error::Forbidden(message) => Self::Forbidden(message),
            auth::Error::Validation(message) => Self::BadRequest(message),
            auth::Error::InvalidCredentials => Self::InvalidCredentials,
            auth::Error::Unauthorized => Self::Unauthorized,
            auth::Error::EmailUnverified => Self::Forbidden("Verify your email before logging in"),
            auth::Error::AccountUnavailable => Self::Forbidden("The account is unavailable"),
            auth::Error::Conflict => Self::Conflict("The username or email is already in use"),
            auth::Error::InvalidToken => {
                Self::BadRequest("The verification token is invalid or expired")
            }
            auth::Error::SessionNotFound => Self::SessionNotFound,
            auth::Error::RateLimited | auth::Error::Security(security::Error::Busy) => {
                Self::RateLimited
            }
            error => {
                tracing::error!(%error, "Authentication operation failed");
                Self::Internal
            }
        }
    }
}

impl From<access::Error> for ApiError {
    fn from(error: access::Error) -> Self {
        match error {
            access::Error::Validation(message) => Self::BadRequest(message),
            access::Error::Forbidden(message) => Self::Forbidden(message),
            access::Error::NotFound(message) => Self::ResourceNotFound(message),
            access::Error::Conflict(message) => Self::Conflict(message),
            access::Error::Unauthorized => Self::Unauthorized,
            access::Error::Bitfield(_) => Self::BadRequest("Invalid or unknown permission flags"),
            error => {
                tracing::error!(%error, "Access-control operation failed");
                Self::Internal
            }
        }
    }
}

impl From<context::Error> for ApiError {
    fn from(error: context::Error) -> Self {
        match error {
            context::Error::Validation(message) => Self::BadRequest(message),
            context::Error::NotFound(message) => Self::ResourceNotFound(message),
            context::Error::Conflict(message) => Self::Conflict(message),
            context::Error::InstanceSuspended => Self::InstanceSuspended,
            context::Error::Busy => Self::Unavailable,
            context::Error::Remote(error) => Self::Node(error),
            context::Error::Access(error) => Self::from(error),
            context::Error::Dns(_) | context::Error::DnsTimeout(_) => Self::Unavailable,
            error => {
                tracing::error!(%error, "Service operation failed");
                Self::Internal
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let data = ErrorData {
            message: self.to_string(),
            reason: matches!(self, Self::InstanceSuspended).then_some("instance_suspended"),
        };
        let mut response = ApiResponse::new(status, data).into_response();

        if status == StatusCode::UNAUTHORIZED {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Bearer"),
            );
        }

        response
    }
}
