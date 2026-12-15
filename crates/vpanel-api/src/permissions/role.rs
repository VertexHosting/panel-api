use serde::Serialize;

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Owner,
    Everyone,
    Custom,
}

impl Kind {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "owner" => Some(Self::Owner),
            "everyone" => Some(Self::Everyone),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }
}
