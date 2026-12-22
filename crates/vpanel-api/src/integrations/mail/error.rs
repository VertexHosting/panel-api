#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("Email request failed")]
    Request(#[from] reqwest::Error),

    #[error("Resend rejected the email (HTTP {0})")]
    Rejected(reqwest::StatusCode),

    #[error("Email queue is full or unavailable")]
    QueueUnavailable,

    #[error("Email worker failed")]
    Worker(#[from] tokio::task::JoinError),

    #[error("Email worker did not drain before the shutdown deadline")]
    ShutdownTimeout,
}
