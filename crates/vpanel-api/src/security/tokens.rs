use super::SecurityError;
use sha2::{Digest, Sha256};

const RANDOM_BYTES: usize = 32;

const ENCODED_BYTES: usize = RANDOM_BYTES * 2;

pub struct Token {
    pub raw: String,
    pub hash: Vec<u8>,
}

impl Token {
    pub fn session() -> Result<Self, SecurityError> {
        Self::generate("vps_")
    }

    pub fn api_key() -> Result<Self, SecurityError> {
        Self::generate("vpk_")
    }

    pub fn panel_api_key() -> Result<Self, SecurityError> {
        Self::generate("vpa_")
    }

    pub fn extension_secret() -> Result<Self, SecurityError> {
        Self::generate("vpxs_")
    }

    pub fn extension_code() -> Result<Self, SecurityError> {
        Self::generate("vpxc_")
    }

    pub fn extension_frame() -> Result<Self, SecurityError> {
        Self::generate("vpxf_")
    }

    pub fn extension_preview() -> Result<Self, SecurityError> {
        Self::generate("vpxp_")
    }

    pub fn verification() -> Result<Self, SecurityError> {
        Self::generate("vpv_")
    }

    fn generate(prefix: &str) -> Result<Self, SecurityError> {
        let mut bytes = [0_u8; RANDOM_BYTES];
        getrandom::fill(&mut bytes)?;

        let raw = format!("{prefix}{}", hex::encode(bytes));
        let hash = digest(raw.as_bytes());

        Ok(Self { raw, hash })
    }
}

pub fn session_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vps_")
}

pub fn api_key_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpk_")
}

pub fn panel_api_key_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpa_")
}

pub fn extension_secret_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpxs_")
}

pub fn extension_code_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpxc_")
}

pub fn extension_frame_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpxf_")
}

pub fn extension_preview_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpxp_")
}

pub fn verification_hash(raw: &str) -> Option<Vec<u8>> {
    validated_hash(raw, "vpv_")
}

pub fn digest(value: &[u8]) -> Vec<u8> {
    Sha256::digest(value).to_vec()
}

fn validated_hash(raw: &str, prefix: &str) -> Option<Vec<u8>> {
    let encoded = raw.strip_prefix(prefix)?;

    if encoded.len() != ENCODED_BYTES || !encoded.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }

    Some(digest(raw.as_bytes()))
}
