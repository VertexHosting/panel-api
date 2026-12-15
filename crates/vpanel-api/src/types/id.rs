use serde::{Deserialize, Deserializer, de::Error as _};

pub struct Snowflake(pub i64);

impl<'de> Deserialize<'de> for Snowflake {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        let id = value.parse::<i64>().ok().filter(|id| *id > 0);

        if value.starts_with('0') || !value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(D::Error::custom(
                "Expected a positive snowflake ID as a decimal string",
            ));
        }

        id.map(Self)
            .ok_or_else(|| D::Error::custom("Invalid snowflake ID"))
    }
}
