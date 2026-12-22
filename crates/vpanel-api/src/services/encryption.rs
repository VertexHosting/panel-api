mod envelope;
mod error;

use self::envelope::{Envelope, MAX_PLAINTEXT_BYTES, NONCE_BYTES, associated_data, header};
use crate::config::encryption::EncryptionConfig;
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use std::{collections::BTreeMap, sync::Arc};
use zeroize::Zeroizing;

pub use self::error::EncryptionError;

/// Domain-separate secrets and bind them to an immutable record ID and current endpoint.
pub struct Context<'a> {
    pub purpose: &'static str,
    pub record_id: i64,
    pub binding: &'a str,
}

struct Keyring {
    active_key_id: u32,
    keys: BTreeMap<u32, Zeroizing<[u8; 32]>>,
}

#[derive(Clone)]
pub struct EncryptionService {
    keyring: Arc<Keyring>,
}

impl EncryptionService {
    pub fn new(config: EncryptionConfig) -> Self {
        Self {
            keyring: Arc::new(Keyring {
                active_key_id: config.active_key_id,
                keys: config.keys,
            }),
        }
    }

    pub fn active_key_id(&self) -> u32 {
        self.keyring.active_key_id
    }

    pub fn encrypt(
        &self,
        context: &Context<'_>,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, EncryptionError> {
        if plaintext.len() > MAX_PLAINTEXT_BYTES {
            return Err(EncryptionError::PayloadTooLarge);
        }

        let key_id = self.active_key_id();
        let cipher = self.cipher(key_id)?;
        let mut nonce = [0_u8; NONCE_BYTES];
        getrandom::fill(&mut nonce)?;

        let aad = associated_data(context, key_id);
        let payload = Payload {
            msg: plaintext,
            aad: &aad,
        };
        let ciphertext = cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| EncryptionError::Authentication)?;

        let mut bytes = header(key_id, &nonce);
        bytes.extend_from_slice(&ciphertext);

        Ok(bytes)
    }

    pub fn decrypt(
        &self,
        context: &Context<'_>,
        bytes: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, EncryptionError> {
        let envelope = Envelope::parse(bytes)?;
        let cipher = self.cipher(envelope.key_id)?;
        let aad = associated_data(context, envelope.key_id);
        let payload = Payload {
            msg: envelope.ciphertext,
            aad: &aad,
        };

        let plaintext = cipher
            .decrypt(&XNonce::from(envelope.nonce), payload)
            .map_err(|_| EncryptionError::Authentication)?;

        Ok(Zeroizing::new(plaintext))
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let mut keys = BTreeMap::new();
        keys.insert(1, Zeroizing::new([1_u8; 32]));

        Self::new(EncryptionConfig {
            active_key_id: 1,
            keys,
        })
    }

    fn cipher(&self, key_id: u32) -> Result<XChaCha20Poly1305, EncryptionError> {
        let key = self
            .keyring
            .keys
            .get(&key_id)
            .ok_or(EncryptionError::MissingKey(key_id))?;

        XChaCha20Poly1305::new_from_slice(key.as_ref()).map_err(|_| EncryptionError::InvalidKey)
    }
}
