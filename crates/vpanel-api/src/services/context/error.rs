#[derive(Debug, thiserror::Error)]
pub enum ServiceError {
    #[error(transparent)]
    Webhook(#[from] crate::webhooks::PublishError),

    #[error(transparent)]
    WebhookSigning(#[from] crate::webhooks::signing::WebhookSigningError),

    #[error("{0}")]
    Validation(&'static str),

    #[error("{0}")]
    NotFound(&'static str),

    #[error("{0}")]
    Conflict(&'static str),

    #[error("Instance is suspended")]
    InstanceSuspended,

    #[error("Private HTTP endpoint DNS could not be resolved")]
    Dns(#[source] std::io::Error),

    #[error("Private HTTP endpoint DNS timed out")]
    DnsTimeout(#[source] tokio::time::error::Elapsed),

    #[error("Stored vNode {node_id} credentials could not be decrypted")]
    StoredCredentials {
        node_id: i64,
        #[source]
        source: crate::services::encryption::EncryptionError,
    },

    #[error("Stored vNode {0} token has an invalid format")]
    InvalidStoredToken(i64),

    #[error("vNode monitoring is busy")]
    Busy,

    #[error(transparent)]
    Remote(#[from] crate::services::vnodes::transport::Failure),

    #[error(transparent)]
    Security(#[from] crate::security::SecurityError),

    #[error("Service database operation failed")]
    Database(#[source] sqlx::Error),

    #[error(transparent)]
    Access(#[from] crate::services::access::AccessError),

    #[error(transparent)]
    Encryption(#[from] crate::services::encryption::EncryptionError),

    #[error(transparent)]
    Ids(#[from] crate::services::ids::IdError),
}

impl From<sqlx::Error> for ServiceError {
    fn from(error: sqlx::Error) -> Self {
        if let Some(database) = error.as_database_error() {
            if database.table() == Some("webhook_subscriptions") && database.is_unique_violation() {
                return Self::Conflict(
                    "This webhook already has a subscription with the same event and filters",
                );
            }
            if database.constraint() == Some("extensions_slug_key") {
                return Self::Conflict("An extension with this ID is already installed");
            }
            if database.constraint() == Some("vpanel_config_theme") {
                return Self::Conflict("The theme is in use or its base layout does not match");
            }
            if database.constraint() == Some("vpanel_config_name") {
                return Self::Conflict("That preset name is already in use");
            }
            if database.constraint() == Some("workspaces_owner_name") {
                return Self::Conflict("You already have a workspace with that name");
            }
            if database.is_unique_violation() {
                return Self::Conflict("The location slug or vNode endpoint is already in use");
            }

            // PostgreSQL reports RESTRICT as 23001 on newer versions.
            if database.is_foreign_key_violation() || database.code().as_deref() == Some("23001") {
                return Self::Conflict("The location is still referenced by a vNode");
            }
        }

        Self::Database(error)
    }
}
