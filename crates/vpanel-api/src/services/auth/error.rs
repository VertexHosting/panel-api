#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error(transparent)]
    Webhook(#[from] crate::webhooks::PublishError),

    #[error(transparent)]
    Access(#[from] crate::services::access::AccessError),

    #[error("{0}")]
    Forbidden(&'static str),

    #[error("{0}")]
    Validation(&'static str),

    #[error("Invalid email or password")]
    InvalidCredentials,

    #[error("Authentication required")]
    Unauthorized,

    #[error("Unrecognized IP")]
    UnrecognizedIp,

    #[error("Login verification email requested too recently")]
    LoginEmailCooldown,

    #[error("Unable to queue the login verification email")]
    MailUnavailable,

    #[error("Verify your email before logging in")]
    EmailUnverified,

    #[error("The account is unavailable")]
    AccountUnavailable,

    #[error("The username or email is already in use")]
    Conflict,

    #[error("The verification token is invalid or expired")]
    InvalidToken,

    #[error("Session not found")]
    SessionNotFound,

    #[error("Too many attempts; retry later")]
    RateLimited,

    #[error("Authentication database operation failed")]
    Database(#[source] sqlx::Error),

    #[error(transparent)]
    Security(#[from] crate::security::SecurityError),

    #[error(transparent)]
    Ids(#[from] crate::services::ids::IdError),
}

impl From<sqlx::Error> for AuthError {
    fn from(error: sqlx::Error) -> Self {
        if error
            .as_database_error()
            .is_some_and(|error| error.is_unique_violation())
        {
            return Self::Conflict;
        }

        Self::Database(error)
    }
}
