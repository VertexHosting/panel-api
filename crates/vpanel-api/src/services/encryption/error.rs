#[derive(Debug, thiserror::Error)]
pub enum EncryptionError {
    #[error("Could not obtain an encryption nonce")]
    Random(#[from] getrandom::Error),

    #[error("Encryption key {0} is unavailable")]
    MissingKey(u32),

    #[error("Encryption key has an invalid length")]
    InvalidKey,

    #[error("Encrypted value has an unsupported or malformed envelope")]
    Malformed,

    #[error("Encrypted value could not be authenticated")]
    Authentication,

    #[error("Encryption payload exceeds its size limit")]
    PayloadTooLarge,
}
