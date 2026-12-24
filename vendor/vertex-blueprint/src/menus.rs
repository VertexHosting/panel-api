//! Panel menus are package metadata. They never become guest provisioning instructions.
use crate::{Error, Manifest, invalid, resolved::safe_path};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuScope {
    Instance,
    Application,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Menu {
    pub scope: MenuScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<String>,
    pub name: String,
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<MenuItem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuItemType {
    InputInt,
    InputStr,
    Select,
    Bool,
    Slider,
    Button,
    Label,
    #[serde(rename = "readonly")]
    ReadOnly,
    Progress,
    Badge,
    Separator,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    #[serde(rename = "type")]
    pub kind: MenuItemType,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Archive path. Use Package::menu_script to read the unmodified source.
    pub script: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u16,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub options: Map<String, Value>,
    pub accent_color: Option<String>,
    #[serde(default)]
    pub confirm: bool,
    pub confirmation_msg: Option<String>,
    #[serde(default)]
    pub destructive: bool,
}

fn default_timeout() -> u16 {
    30
}

fn valid_name(name: &str) -> bool {
    (1..=50).contains(&name.trim().chars().count()) && !name.chars().any(char::is_control)
}

fn valid_text(text: Option<&str>, limit: usize) -> bool {
    text.is_none_or(|s| !s.contains('\0') && s.trim().chars().count() <= limit)
}

fn valid_option(value: &Value) -> bool {
    match value {
        Value::String(text) => !text.contains('\0'),
        Value::Array(values) => values.iter().all(valid_option),
        Value::Object(map) => map
            .iter()
            .all(|(k, v)| !k.contains('\0') && valid_option(v)),
        Value::Null => false,
        _ => true,
    }
}

impl Menu {
    pub(crate) fn validate(&self, manifest: &Manifest) -> Result<(), Error> {
        match (self.scope, self.application.as_deref()) {
            (MenuScope::Instance, None) => {}
            (MenuScope::Instance, Some(_)) => {
                return Err(invalid("Instance menus cannot target an application"));
            }
            (MenuScope::Application, None) if manifest.application.is_some() => {}
            (MenuScope::Application, Some(key)) => {
                if !manifest
                    .applications
                    .iter()
                    .any(|app| app.key.as_deref() == Some(key))
                {
                    return Err(invalid(format!(
                        "Menu {:?} targets unknown application {key:?}",
                        self.name
                    )));
                }
            }
            (MenuScope::Application, None) => {
                return Err(invalid(format!(
                    "Menu {:?} requires [application] or an application key from [[applications]]",
                    self.name
                )));
            }
        }
        if !valid_name(&self.name) || !valid_text(self.description.as_deref(), 2048) {
            return Err(invalid("Invalid menu name or description"));
        }
        for (index, item) in self.items.iter().enumerate() {
            if let Err(message) = item.validate(manifest) {
                return Err(invalid(format!(
                    "Menu {:?}, item {}: {message}",
                    self.name,
                    index + 1
                )));
            }
        }
        Ok(())
    }
}

impl MenuItem {
    fn validate(&self, manifest: &Manifest) -> Result<(), &'static str> {
        use MenuItemType::{Label, Separator};

        if !self
            .name
            .as_deref()
            .map_or(self.kind == Separator, valid_name)
            || !valid_text(self.description.as_deref(), 1000)
        {
            return Err("invalid item name or description");
        }
        match (self.kind, self.script.as_deref()) {
            (Label | Separator, None) => {}
            (Label | Separator, Some(_)) => {
                return Err("labels and separators cannot have scripts");
            }
            (_, None) => return Err("a script is required"),
            (_, Some(path)) => {
                if !path.starts_with("Scripts/") || !safe_path(path) {
                    return Err("use a safe script path under Scripts/");
                }
                if manifest.installation.as_ref().is_some_and(|install| {
                    install.script == path || install.assets.iter().any(|asset| asset == path)
                }) {
                    return Err("menu scripts cannot also be installation scripts or assets");
                }
            }
        }
        if !(1..=300).contains(&self.timeout_seconds) {
            return Err("timeout_seconds must be between 1 and 300");
        }
        if self.accent_color.as_ref().is_some_and(|color| {
            color.len() != 6 || !color.bytes().all(|byte| byte.is_ascii_hexdigit())
        }) {
            return Err("accent_color must be six hexadecimal characters without #");
        }
        if !self.confirm && (self.destructive || self.confirmation_msg.is_some()) {
            return Err("destructive actions and confirmation messages require confirm = true");
        }
        if !valid_text(self.confirmation_msg.as_deref(), 500) {
            return Err("invalid confirmation message");
        }
        if !self
            .options
            .iter()
            .all(|(k, v)| !k.contains('\0') && valid_option(v))
        {
            return Err("options must be JSON-compatible values without NUL bytes");
        }
        Ok(())
    }
}
