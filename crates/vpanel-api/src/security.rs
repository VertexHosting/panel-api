pub mod email;
pub mod passwords;
pub mod secret;
pub mod tokens;

#[derive(Debug, thiserror::Error)]
pub enum SecurityError {
    #[error("Could not obtain secure random bytes")]
    Random(#[from] getrandom::Error),

    #[error("Password hashing failed")]
    Password(#[from] argon2::password_hash::Error),

    #[error("Stored password hash is invalid")]
    PasswordFormat(#[from] argon2::password_hash::phc::Error),

    #[error("Password worker failed")]
    Worker(#[from] tokio::task::JoinError),

    #[error("Password workers are busy; retry shortly")]
    Busy,
}
