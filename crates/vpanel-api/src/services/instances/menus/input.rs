use crate::{
    db::instances::menus::{ItemFields, MenuItemType},
    services::context::{ServiceError, validation},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const MAX_SCRIPT_BYTES: usize = 256 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MenuInput {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MenuItemInput {
    pub name: Option<String>,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub item_type: MenuItemType,
    pub script: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: i32,
    #[serde(default)]
    pub options: Map<String, Value>,
    pub accent_color: Option<String>,
    #[serde(default)]
    pub confirm: bool,
    pub confirmation_msg: Option<String>,
    #[serde(default)]
    pub destructive: bool,
}

impl MenuInput {
    pub(super) fn validate(mut self) -> Result<Self, ServiceError> {
        self.name = name(&self.name)?.to_owned();
        self.description = text(
            self.description,
            2048,
            "Invalid menu description (max 2048 characters)",
        )?;
        Ok(self)
    }
}

impl MenuItemInput {
    pub(super) fn validate(mut self) -> Result<Self, ServiceError> {
        use MenuItemType::{Label, SeparatorIBarelyKnowHer as Separator};

        match self.name.as_deref() {
            Some(value) => self.name = Some(name(value)?.to_owned()),
            None if matches!(self.item_type, Separator) => {}
            None => return Err(ServiceError::Validation("A menu item name is required")),
        }

        self.description = text(
            self.description,
            1000,
            "Invalid item description (max 1000 characters)",
        )?;
        self.accent_color = validation::color(self.accent_color)?;

        match (self.item_type, self.script.as_deref()) {
            (Label | Separator, Some(_)) => {
                return Err(ServiceError::Validation(
                    "Labels and separators cannot have scripts",
                ));
            }
            (Label | Separator, None) => {}
            (_, None) => return Err(ServiceError::Validation("This menu item needs a script")),
            (_, Some(script))
                if script.trim().is_empty()
                    || script.contains('\0')
                    || script.len() > MAX_SCRIPT_BYTES =>
            {
                return Err(ServiceError::Validation(
                    "Provide a nonempty script up to 256 KiB without NUL bytes",
                ));
            }
            _ => {}
        }
        if !(1..=300).contains(&self.timeout_seconds) {
            return Err(ServiceError::Validation(
                "Timeout must be between 1 and 300 seconds",
            ));
        }
        if self
            .options
            .iter()
            .any(|(k, v)| k.contains('\0') || contains_nul(v))
        {
            return Err(ServiceError::Validation(
                "Item options cannot contain NUL bytes",
            ));
        }
        super::values::validate_options(self.item_type, &self.options)?;

        self.confirmation_msg = text(
            self.confirmation_msg,
            500,
            "Invalid confirmation message (max 500 characters)",
        )?;
        if !self.confirm && (self.destructive || self.confirmation_msg.is_some()) {
            return Err(ServiceError::Validation(
                "Enable confirmation for destructive actions or custom prompts",
            ));
        }
        Ok(self)
    }

    pub(super) fn fields(&self) -> ItemFields<'_> {
        ItemFields {
            name: self.name.as_deref(),
            description: self.description.as_deref(),
            script: self.script.as_deref(),
            timeout_seconds: self.timeout_seconds,
            options: &self.options,
            item_type: self.item_type,
            accent_color: self.accent_color.as_deref(),
            confirm: self.confirm,
            confirmation_msg: self.confirmation_msg.as_deref(),
            destructive: self.destructive,
        }
    }
}

fn default_timeout() -> i32 {
    30
}

fn name(value: &str) -> Result<&str, ServiceError> {
    let trimmed = value.trim();
    if !(1..=50).contains(&trimmed.chars().count()) || value.chars().any(char::is_control) {
        return Err(ServiceError::Validation(
            "Use a name of 1–50 characters on one line",
        ));
    }
    Ok(trimmed)
}

fn text(
    value: Option<String>,
    limit: usize,
    message: &'static str,
) -> Result<Option<String>, ServiceError> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value.trim();
    if value.contains('\0') || value.chars().count() > limit {
        return Err(ServiceError::Validation(message));
    }
    Ok((!value.is_empty()).then(|| value.to_owned()))
}

// PostgreSQL JSONB rejects NUL even in nested strings and object keys.
fn contains_nul(value: &Value) -> bool {
    match value {
        Value::String(s) => s.contains('\0'),
        Value::Array(values) => values.iter().any(contains_nul),
        Value::Object(map) => map.iter().any(|(k, v)| k.contains('\0') || contains_nul(v)),
        _ => false,
    }
}
