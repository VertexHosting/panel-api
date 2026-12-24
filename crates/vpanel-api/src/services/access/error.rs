#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    #[error(transparent)]
    Webhook(#[from] crate::webhooks::PublishError),

    #[error("{0}")]
    Validation(&'static str),

    #[error("{0}")]
    Forbidden(&'static str),

    #[error("{0}")]
    NotFound(&'static str),

    #[error("{0}")]
    Conflict(&'static str),

    #[error("Authentication required")]
    Unauthorized,

    #[error("Access-control database operation failed")]
    Database(#[source] sqlx::Error),

    #[error(transparent)]
    Bitfield(#[from] crate::permissions::PermissionError),

    #[error("Stored permissions are invalid")]
    StoredPermissions(#[source] crate::permissions::PermissionError),

    #[error("Stored role kind is invalid")]
    StoredRoleKind,

    #[error("System roles have not been initialized")]
    Uninitialized,

    #[error("Stored audit data is invalid")]
    StoredAudit(#[from] serde_json::Error),

    #[error(transparent)]
    Ids(#[from] crate::services::ids::IdError),
}

impl From<sqlx::Error> for AccessError {
    fn from(error: sqlx::Error) -> Self {
        if error
            .as_database_error()
            .is_some_and(|error| error.is_unique_violation())
        {
            return Self::Conflict("A conflicting role or assignment already exists");
        }

        Self::Database(error)
    }
}
