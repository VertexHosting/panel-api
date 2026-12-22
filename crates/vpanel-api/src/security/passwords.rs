use super::{SecurityError, tokens::Token};
use argon2::{Argon2, PasswordHasher, PasswordVerifier, password_hash::phc::PasswordHash};
use std::sync::Arc;
use tokio::sync::Semaphore;

const MAX_WORKERS: usize = 4;

#[derive(Clone)]
pub struct PasswordService {
    workers: Arc<Semaphore>,
    dummy_hash: Arc<str>,
}

impl PasswordService {
    pub async fn new() -> Result<Self, SecurityError> {
        let dummy_password = Token::session()?.raw;
        let dummy_hash =
            tokio::task::spawn_blocking(move || hash_password(&dummy_password)).await??;

        Ok(Self {
            workers: Arc::new(Semaphore::new(MAX_WORKERS)),
            dummy_hash: Arc::from(dummy_hash),
        })
    }

    pub async fn hash(&self, password: String) -> Result<String, SecurityError> {
        let permit = self
            .workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| SecurityError::Busy)?;

        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            hash_password(&password)
        })
        .await?
    }

    pub async fn verify(
        &self,
        password: String,
        stored_hash: Option<String>,
    ) -> Result<bool, SecurityError> {
        let exists = stored_hash.is_some();
        let hash = stored_hash.unwrap_or_else(|| self.dummy_hash.to_string());
        let permit = self
            .workers
            .clone()
            .try_acquire_owned()
            .map_err(|_| SecurityError::Busy)?;

        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            let parsed = PasswordHash::new(&hash)?;

            match Argon2::default().verify_password(password.as_bytes(), &parsed) {
                Ok(()) => Ok(exists),
                Err(argon2::password_hash::Error::PasswordInvalid) => Ok(false),
                Err(error) => Err(SecurityError::Password(error)),
            }
        })
        .await?
    }
}

fn hash_password(password: &str) -> Result<String, SecurityError> {
    // Argon2's defaults are Argon2id v19, 19 MiB memory, two iterations and one lane.
    let hash: PasswordHash = Argon2::default().hash_password(password.as_bytes())?;

    Ok(hash.to_string())
}
