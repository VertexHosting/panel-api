use super::setting;
use crate::error::{AppError, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::collections::BTreeMap;
use zeroize::Zeroizing;

pub struct EncryptionConfig {
    pub active_key_id: u32,
    pub keys: BTreeMap<u32, Zeroizing<[u8; 32]>>,
}

impl EncryptionConfig {
    pub fn load() -> Result<Self> {
        let encoded = Zeroizing::new(setting("ENCRYPTION_KEYS", "")?);

        if encoded.trim().is_empty() {
            return Err(AppError::MissingConfiguration("ENCRYPTION_KEYS"));
        }

        let mut keys = BTreeMap::new();

        for entry in encoded.split(',') {
            let (id, encoded_key) = entry.trim().split_once(':').ok_or(AppError::Configuration(
                "ENCRYPTION_KEYS must contain id:base64-key entries",
            ))?;

            let id = id
                .parse::<u32>()
                .ok()
                .filter(|id| *id > 0)
                .ok_or(AppError::Configuration(
                    "Encryption key IDs must be positive 32-bit integers",
                ))?;

            let decoded = Zeroizing::new(STANDARD.decode(encoded_key).map_err(|_| {
                AppError::Configuration("Encryption keys must use standard base64")
            })?);

            if decoded.len() != 32 {
                return Err(AppError::Configuration(
                    "Every encryption key must decode to exactly 32 bytes",
                ));
            }

            let mut key = Zeroizing::new([0_u8; 32]);
            key.copy_from_slice(&decoded);

            if keys.insert(id, key).is_some() {
                return Err(AppError::Configuration("Encryption key IDs must be unique"));
            }
        }

        let active_key_id = setting("ENCRYPTION_ACTIVE_KEY_ID", "1")?
            .parse::<u32>()
            .map_err(|_| AppError::Configuration("ENCRYPTION_ACTIVE_KEY_ID must be a key ID"))?;

        if !keys.contains_key(&active_key_id) {
            return Err(AppError::Configuration(
                "ENCRYPTION_ACTIVE_KEY_ID is missing from ENCRYPTION_KEYS",
            ));
        }

        Ok(Self {
            active_key_id,
            keys,
        })
    }
}
