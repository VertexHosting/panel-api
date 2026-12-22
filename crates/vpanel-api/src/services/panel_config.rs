use crate::{
    db::{
        Transaction,
        panel_config::{self, Appearance, Preset, PublicConfig},
        themes,
    },
    permissions::Permission,
    services::{
        access::Actor,
        context::{AuditEvent, ServiceContext, ServiceError},
        sessions::Principal,
    },
};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigPresetInput {
    name: String,
    panel_name: String,
    registration_enabled: bool,
    appearance: Option<Appearance>,
    #[serde(default, deserialize_with = "theme_selection")]
    theme_id: Option<Option<String>>,
}

pub enum ConfigPresetAction {
    Update(ConfigPresetInput),
    Activate,
    Delete,
}

#[derive(Clone)]
pub struct PanelConfigService {
    context: ServiceContext,
}

impl ConfigPresetInput {
    async fn selection(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        preset: Option<&Preset>,
    ) -> Result<(Appearance, Option<i64>), ServiceError> {
        let existing = preset.and_then(|preset| preset.theme_id.as_deref());
        let selected = self
            .theme_id
            .as_ref()
            .map(|value| value.as_deref())
            .unwrap_or(existing);
        if existing != selected {
            require_theme_access(actor)?;
        }
        let Some(value) = selected else {
            return Ok((
                self.appearance
                    .or(preset.map(|p| p.appearance))
                    .unwrap_or_default(),
                None,
            ));
        };

        let id = value
            .parse::<i64>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or(ServiceError::Validation("Invalid theme ID"))?;
        let base = themes::get_appearance(tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Theme not found"))?;
        Ok((base, Some(id)))
    }

    fn validate(&self) -> Result<(), ServiceError> {
        if !(1..=64).contains(&self.name.trim().chars().count())
            || self.name.chars().any(char::is_control)
        {
            return Err(ServiceError::Validation(
                "Use a preset name between 1 and 64 characters",
            ));
        }
        if !(1..=48).contains(&self.panel_name.trim().chars().count())
            || self
                .panel_name
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(ServiceError::Validation(
                "Use a panel name between 1 and 48 characters",
            ));
        }
        Ok(())
    }
}

impl PanelConfigService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn initialize_panel_config(&self) -> Result<(), ServiceError> {
        panel_config::initialize_panel_config(self.context.pool(), self.context.next_id()?).await?;
        self.get_panel_config().await?;
        Ok(())
    }

    pub async fn get_panel_config(&self) -> Result<PublicConfig, ServiceError> {
        Ok(panel_config::get_panel_config(self.context.pool()).await?)
    }

    pub async fn list_config_presets(&self) -> Result<Vec<Preset>, ServiceError> {
        Ok(panel_config::list_config_presets(self.context.pool()).await?)
    }

    pub async fn create_config_preset(
        &self,
        user: &Principal,
        input: ConfigPresetInput,
    ) -> Result<String, ServiceError> {
        input.validate()?;
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, Permission::PanelConfigCreate)
            .await?;
        actor.require(Permission::PanelConfigView)?;
        let (appearance, theme_id) = input.selection(&mut tx, &actor, None).await?;
        let id = self.context.next_id()?;
        panel_config::create_config_preset(
            &mut tx,
            id,
            input.name.trim(),
            input.panel_name.trim(),
            input.registration_enabled,
            appearance,
            theme_id,
        )
        .await?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
                    resource: "panel_config",
                    resource_id: id,
                    action: "panel_config.created",
                    details: json!({"name": input.name.trim(), "appearance": appearance, "theme_id": theme_id.map(|id|id.to_string())}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(id.to_string())
    }

    pub async fn change_config_preset(
        &self,
        user: &Principal,
        id: i64,
        action: ConfigPresetAction,
    ) -> Result<(), ServiceError> {
        let permission = match action {
            ConfigPresetAction::Update(_) => Permission::PanelConfigUpdate,
            ConfigPresetAction::Activate => Permission::PanelConfigActivate,
            ConfigPresetAction::Delete => Permission::PanelConfigDelete,
        };
        let (mut tx, actor) = self
            .context
            .access
            .begin_admin_transaction(user, permission)
            .await?;
        actor.require(Permission::PanelConfigView)?;
        let preset = panel_config::lock_config_preset(&mut tx, id)
            .await?
            .ok_or(ServiceError::NotFound("Preset not found"))?;
        let event = match action {
            ConfigPresetAction::Update(input) => {
                if preset.active {
                    actor.require(Permission::PanelConfigActivate)?;
                }
                input.validate()?;
                let (appearance, theme_id) =
                    input.selection(&mut tx, &actor, Some(&preset)).await?;
                panel_config::update_config_preset(
                    &mut tx,
                    id,
                    input.name.trim(),
                    input.panel_name.trim(),
                    input.registration_enabled,
                    appearance,
                    theme_id,
                )
                .await?;
                "panel_config.updated"
            }
            ConfigPresetAction::Activate => {
                if preset.active {
                    return Ok(());
                }
                if preset.theme_id.is_some()
                    || panel_config::get_panel_config(&mut *tx)
                        .await?
                        .theme_id
                        .is_some()
                {
                    require_theme_access(&actor)?;
                }
                panel_config::activate_config_preset(&mut tx, id).await?;
                "panel_config.activated"
            }
            ConfigPresetAction::Delete => {
                if preset.active {
                    return Err(ServiceError::Conflict(
                        "Activate another preset before deleting this one",
                    ));
                }
                panel_config::delete_config_preset(&mut tx, id).await?;
                "panel_config.deleted"
            }
        };
        let after = panel_config::lock_config_preset(&mut tx, id).await?;
        self.context
            .record_audit_event(
                &mut tx,
                AuditEvent {
                    actor: *user,
                    resource: "panel_config",
                    resource_id: id,
                    action: event,
                    details: json!({"before":preset, "after":after}),
                },
            )
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

// Omitted fields from older clients preserve the existing theme. Explicit null clears it.
fn theme_selection<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(de).map(Some)
}

fn require_theme_access(actor: &Actor) -> Result<(), ServiceError> {
    actor.require(Permission::ThemesView)?;
    actor.require(Permission::ThemesApply)?;
    Ok(())
}
