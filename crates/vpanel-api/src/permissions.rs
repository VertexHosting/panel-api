pub mod catalog;
pub mod role;
pub mod workspaces;

use num_bigint::BigUint;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use std::{fmt, str::FromStr};

pub use self::catalog::Permission;

const MAX_BITS: u64 = 4096;
const MAX_DECIMAL_DIGITS: usize = 1234;

#[derive(Debug, thiserror::Error)]
pub enum PermissionError {
    #[error("Permissions must be a canonical nonnegative decimal string")]
    InvalidDecimal,

    #[error("Permission bitfield is too large")]
    TooLarge,

    #[error("Permission bitfield contains unknown flags")]
    UnknownFlags,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bitfield(BigUint);

impl Bitfield {
    pub fn flag(permission: Permission) -> Self {
        Self::from_bit(permission as u16)
    }

    pub fn from_bit(bit: u16) -> Self {
        Self(BigUint::from(1_u8) << usize::from(bit))
    }

    pub fn all() -> Self {
        let mut permissions = Self::default();

        for definition in catalog::ALL {
            permissions.include(&Self::flag(definition.permission));
        }

        permissions
    }

    pub fn everyone() -> Self {
        let mut permissions = Self::default();

        for definition in catalog::ALL.iter().filter(|definition| definition.default) {
            permissions.include(&Self::flag(definition.permission));
        }

        permissions
    }

    pub fn contains(&self, permission: Permission) -> bool {
        self.contains_all(&Self::flag(permission))
    }

    pub fn contains_all(&self, permissions: &Self) -> bool {
        (&self.0 & &permissions.0) == permissions.0
    }

    pub fn contains_bit(&self, bit: u16) -> bool {
        let flag = BigUint::from(1_u8) << usize::from(bit);

        (&self.0 & &flag) == flag
    }

    pub fn include(&mut self, permissions: &Self) {
        self.0 |= &permissions.0;
    }

    pub fn intersect(&mut self, mask: &Self) {
        self.0 &= &mask.0;
    }

    pub fn exclude(&mut self, mask: &Self) {
        self.0 -= &self.0 & &mask.0;
    }

    pub fn intersects(&self, mask: &Self) -> bool {
        (&self.0 & &mask.0) != BigUint::default()
    }

    pub fn validate_known(&self) -> Result<(), PermissionError> {
        if !Self::all().contains_all(self) {
            return Err(PermissionError::UnknownFlags);
        }

        Ok(())
    }
}

impl FromStr for Bitfield {
    type Err = PermissionError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.len() > MAX_DECIMAL_DIGITS {
            return Err(PermissionError::TooLarge);
        }

        if value.is_empty()
            || (value.len() > 1 && value.starts_with('0'))
            || !value.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(PermissionError::InvalidDecimal);
        }

        let permissions =
            BigUint::parse_bytes(value.as_bytes(), 10).ok_or(PermissionError::InvalidDecimal)?;

        if permissions.bits() > MAX_BITS {
            return Err(PermissionError::TooLarge);
        }

        Ok(Self(permissions))
    }
}

impl fmt::Display for Bitfield {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl Serialize for Bitfield {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

impl<'de> Deserialize<'de> for Bitfield {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;

        value.parse().map_err(D::Error::custom)
    }
}
