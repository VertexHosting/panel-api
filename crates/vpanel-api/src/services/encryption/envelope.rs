use super::{Context, EncryptionError};

const MAGIC: &[u8; 4] = b"VPEN";

const VERSION: u8 = 1;

const KEY_ID_END: usize = 9;

pub(super) const NONCE_BYTES: usize = 24;

pub(super) const HEADER_BYTES: usize = KEY_ID_END + NONCE_BYTES;

pub(super) const TAG_BYTES: usize = 16;

pub(super) const MAX_PLAINTEXT_BYTES: usize = 64 * 1024;

pub(super) struct Envelope<'a> {
    pub key_id: u32,
    pub nonce: [u8; NONCE_BYTES],
    pub ciphertext: &'a [u8],
}

impl<'a> Envelope<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, EncryptionError> {
        if bytes.len() < HEADER_BYTES + TAG_BYTES
            || bytes.len() > HEADER_BYTES + TAG_BYTES + MAX_PLAINTEXT_BYTES
            || bytes.get(..4) != Some(MAGIC.as_slice())
            || bytes.get(4) != Some(&VERSION)
        {
            return Err(EncryptionError::Malformed);
        }

        let key_id = u32::from_be_bytes(
            bytes[5..KEY_ID_END]
                .try_into()
                .map_err(|_| EncryptionError::Malformed)?,
        );
        let nonce = bytes[KEY_ID_END..HEADER_BYTES]
            .try_into()
            .map_err(|_| EncryptionError::Malformed)?;

        Ok(Self {
            key_id,
            nonce,
            ciphertext: &bytes[HEADER_BYTES..],
        })
    }
}

pub(super) fn header(key_id: u32, nonce: &[u8; NONCE_BYTES]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER_BYTES);
    bytes.extend_from_slice(MAGIC);
    bytes.push(VERSION);
    bytes.extend_from_slice(&key_id.to_be_bytes());
    bytes.extend_from_slice(nonce);

    bytes
}

pub(super) fn associated_data(context: &Context<'_>, key_id: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(MAGIC);
    bytes.push(VERSION);
    bytes.extend_from_slice(&key_id.to_be_bytes());
    bytes.extend_from_slice(&(context.purpose.len() as u64).to_be_bytes());
    bytes.extend_from_slice(context.purpose.as_bytes());
    bytes.extend_from_slice(&context.record_id.to_be_bytes());
    bytes.extend_from_slice(context.binding.as_bytes());

    bytes
}
