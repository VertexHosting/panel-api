use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Service(#[from] crate::services::context::ServiceError),

    #[error(transparent)]
    Encryption(#[from] crate::services::encryption::EncryptionError),

    #[error(transparent)]
    Access(#[from] crate::services::access::AccessError),

    #[error("{0}")]
    Configuration(&'static str),

    #[error("{0} is required")]
    MissingConfiguration(&'static str),

    #[error(transparent)]
    Mail(#[from] crate::integrations::mail::MailError),

    #[error(transparent)]
    Auth(#[from] crate::services::auth::AuthError),

    #[error(transparent)]
    Ids(#[from] crate::services::ids::IdError),

    #[error("Could not read .env. Check its syntax and permissions")]
    Dotenv(#[source] dotenvy::Error),

    #[error("DB_DSN is required")]
    DatabaseUrl(#[source] std::env::VarError),

    #[error("DB_DSN must be a PostgreSQL URL")]
    InvalidDatabaseUrl,

    #[error("Invalid {name}")]
    Environment {
        name: &'static str,
        #[source]
        source: std::env::VarError,
    },

    #[error("API_HOST must be an IP and port")]
    ApiHost(#[source] std::net::AddrParseError),

    #[error("DB_MAX_CONNECTIONS must be a positive integer")]
    MaxConnections(#[source] std::num::ParseIntError),

    #[error("Could not connect to PostgreSQL")]
    Database(#[source] sqlx::Error),

    #[error(transparent)]
    Migrations(#[from] crate::db::migrations::MigrationError),

    #[error("Could not bind API listener")]
    Bind(#[source] std::io::Error),

    #[error("Could not read API listener address")]
    ListenerAddress(#[source] std::io::Error),

    #[error("Could not listen for shutdown signals")]
    Shutdown(#[source] std::io::Error),

    #[error("API server failed")]
    Serve(#[source] std::io::Error),
}

pub type Result<T> = std::result::Result<T, AppError>;
