#[derive(Debug, thiserror::Error)]
pub enum IdError {
    #[error("Worker lease database operation failed")]
    Database(#[from] sqlx::Error),

    #[error("Worker lease database operation timed out")]
    Timeout,

    #[error("No snowflake worker IDs are available")]
    Exhausted,

    #[error("Snowflake worker lease is no longer valid")]
    LeaseLost,

    #[error("System clock is outside the reserved snowflake timestamp range")]
    Clock,

    #[error("Snowflake sequence exhausted for this millisecond; retry shortly")]
    SequenceExhausted,

    #[error("Snowflake generator lock is poisoned")]
    Poisoned,
}
