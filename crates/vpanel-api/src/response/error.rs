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

    #[error("Check your email to approve this IP address, then sign in again.")]
    UnrecognizedIp,

    #[error("Check your latest sign-in email or wait a minute before requesting another one.")]
    LoginEmailCooldown,

    #[error("Unable to send a sign-in email. Wait a minute and try again.")]
    MailUnavailable,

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
            Self::Forbidden(_) | Self::InstanceSuspended | Self::UnrecognizedIp => {
                StatusCode::FORBIDDEN
            }
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::RateLimited | Self::LoginEmailCooldown => StatusCode::TOO_MANY_REQUESTS,
            Self::PayloadTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Node(
                crate::services::vnodes::transport::Failure::Timeout
                | crate::services::vnodes::transport::Failure::WriteTimeout,
            ) => StatusCode::GATEWAY_TIMEOUT,
            Self::Node(_) => StatusCode::BAD_GATEWAY,
            Self::Unavailable | Self::MailUnavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::NotFound | Self::SessionNotFound | Self::ResourceNotFound(_) => {
                StatusCode::NOT_FOUND
            }
            Self::MethodNotAllowed => StatusCode::METHOD_NOT_ALLOWED,
        }
    }
}

impl From<auth::AuthError> for ApiError {
    fn from(error: auth::AuthError) -> Self {
        match error {
            auth::AuthError::Access(error) => error.into(),
            auth::AuthError::Forbidden(message) => Self::Forbidden(message),
            auth::AuthError::Validation(message) => Self::BadRequest(message),
            auth::AuthError::InvalidCredentials => Self::InvalidCredentials,
            auth::AuthError::UnrecognizedIp => Self::UnrecognizedIp,
            auth::AuthError::LoginEmailCooldown => Self::LoginEmailCooldown,
            auth::AuthError::MailUnavailable => Self::MailUnavailable,
            auth::AuthError::Unauthorized => Self::Unauthorized,
            auth::AuthError::EmailUnverified => {
                Self::Forbidden("Verify your email before logging in")
            }
            auth::AuthError::AccountUnavailable => Self::Forbidden("The account is unavailable"),
            auth::AuthError::Conflict => Self::Conflict("The username or email is already in use"),
            auth::AuthError::InvalidToken => {
                Self::BadRequest("The verification token is invalid or expired")
            }
            auth::AuthError::SessionNotFound => Self::SessionNotFound,
            auth::AuthError::RateLimited
            | auth::AuthError::Security(security::SecurityError::Busy) => Self::RateLimited,
            error => {
                tracing::error!(%error, "Authentication operation failed");
                Self::Internal
            }
        }
    }
}

impl From<access::AccessError> for ApiError {
    fn from(error: access::AccessError) -> Self {
        match error {
            access::AccessError::Validation(message) => Self::BadRequest(message),
            access::AccessError::Forbidden(message) => Self::Forbidden(message),
            access::AccessError::NotFound(message) => Self::ResourceNotFound(message),
            access::AccessError::Conflict(message) => Self::Conflict(message),
            access::AccessError::Unauthorized => Self::Unauthorized,
            access::AccessError::Bitfield(_) => {
                Self::BadRequest("Invalid or unknown permission flags")
            }
            error => {
                tracing::error!(%error, "Access-control operation failed");
                Self::Internal
            }
        }
    }
}

impl From<context::ServiceError> for ApiError {
    fn from(error: context::ServiceError) -> Self {
        match error {
            context::ServiceError::Validation(message) => Self::BadRequest(message),
            context::ServiceError::NotFound(message) => Self::ResourceNotFound(message),
            context::ServiceError::Conflict(message) => Self::Conflict(message),
            context::ServiceError::InstanceSuspended => Self::InstanceSuspended,
            context::ServiceError::Busy => Self::Unavailable,
            context::ServiceError::Remote(error) => Self::Node(error),
            context::ServiceError::Access(error) => Self::from(error),
            context::ServiceError::Dns(_) | context::ServiceError::DnsTimeout(_) => {
                Self::Unavailable
            }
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
            reason: match self {
                Self::InstanceSuspended => Some("instance_suspended"),
                Self::UnrecognizedIp => Some("unrecognized_ip"),
                Self::LoginEmailCooldown => Some("login_email_cooldown"),
                _ => None,
            },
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
