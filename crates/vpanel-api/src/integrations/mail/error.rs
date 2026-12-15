#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Email request failed")]
    Request(#[from] reqwest::Error),

    #[error("Resend rejected the email (HTTP {0})")]
    Rejected(reqwest::StatusCode),

    #[error("Could not build frontend link")]
    Url(#[from] url::ParseError),

    #[error("Email queue is full or unavailable")]
    QueueUnavailable,

    #[error("Email worker failed")]
    Worker(#[from] tokio::task::JoinError),

    #[error("Email worker did not drain before the shutdown deadline")]
    ShutdownTimeout,
}
