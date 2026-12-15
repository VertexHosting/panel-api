use crate::{
    db::{
        Transaction,
        panel_config::{self, Appearance, Preset, PublicConfig},
        themes,
    },
    permissions::Permission,
    services::{
        access::Actor,
        inventory::{Change, Error, InventoryService},
        sessions::Principal,
    },
};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone)]
pub struct PanelConfigService {
    inventory: InventoryService,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    name: String,
    panel_name: String,
    registration_enabled: bool,
    appearance: Option<Appearance>,
    #[serde(default, deserialize_with = "theme_selection")]
    theme_id: Option<Option<String>>,
}

// Omitted fields from older clients preserve the existing theme. Explicit null clears it.
fn theme_selection<'de, D: serde::Deserializer<'de>>(
    de: D,
) -> Result<Option<Option<String>>, D::Error> {
    Option::<String>::deserialize(de).map(Some)
}

fn require_theme_access(actor: &Actor) -> Result<(), Error> {
    actor.require(Permission::ThemesView)?;
    actor.require(Permission::ThemesApply)?;
    Ok(())
}

impl Input {
    async fn selection(
        &self,
        tx: &mut Transaction<'_>,
        actor: &Actor,
        preset: Option<&Preset>,
    ) -> Result<(Appearance, Option<i64>), Error> {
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
            .ok_or(Error::Validation("Invalid theme ID"))?;
        let base = themes::appearance(tx, id)
            .await?
            .ok_or(Error::NotFound("Theme not found"))?;
        Ok((base, Some(id)))
    }

    fn validate(&self) -> Result<(), Error> {
        if !(1..=64).contains(&self.name.trim().chars().count())
            || self.name.chars().any(char::is_control)
        {
            return Err(Error::Validation(
                "Use a preset name between 1 and 64 characters",
            ));
        }
        if !(1..=48).contains(&self.panel_name.trim().chars().count())
            || self
                .panel_name
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(Error::Validation(
                "Use a panel name between 1 and 48 characters",
            ));
        }
        Ok(())
    }
}

pub enum Action {
    Update(Input),
    Activate,
    Delete,
}

impl PanelConfigService {
    pub fn new(inventory: InventoryService) -> Self {
        Self { inventory }
    }

    pub async fn initialize(&self) -> Result<(), Error> {
        panel_config::initialize(self.inventory.pool(), self.inventory.next_id()?).await?;
        self.current().await?;
        Ok(())
    }

    pub async fn current(&self) -> Result<PublicConfig, Error> {
        Ok(panel_config::current(self.inventory.pool()).await?)
    }

    pub async fn list(&self) -> Result<Vec<Preset>, Error> {
        Ok(panel_config::list(self.inventory.pool()).await?)
    }

    pub async fn create(&self, user: &Principal, input: Input) -> Result<String, Error> {
        input.validate()?;
        let (mut tx, actor) = self
            .inventory
            .begin(user, Permission::PanelConfigCreate)
            .await?;
        actor.require(Permission::PanelConfigView)?;
        let (appearance, theme_id) = input.selection(&mut tx, &actor, None).await?;
        let id = self.inventory.next_id()?;
        panel_config::create(
            &mut tx,
            id,
            input.name.trim(),
            input.panel_name.trim(),
            input.registration_enabled,
            appearance,
            theme_id,
        )
        .await?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: user.user_id,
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

    pub async fn change(&self, user: &Principal, id: i64, action: Action) -> Result<(), Error> {
        let permission = match action {
            Action::Update(_) => Permission::PanelConfigUpdate,
            Action::Activate => Permission::PanelConfigActivate,
            Action::Delete => Permission::PanelConfigDelete,
        };
        let (mut tx, actor) = self.inventory.begin(user, permission).await?;
        actor.require(Permission::PanelConfigView)?;
        let preset = panel_config::lock(&mut tx, id)
            .await?
            .ok_or(Error::NotFound("Preset not found"))?;
        let event = match action {
            Action::Update(input) => {
                if preset.active {
                    actor.require(Permission::PanelConfigActivate)?;
                }
                input.validate()?;
                let (appearance, theme_id) =
                    input.selection(&mut tx, &actor, Some(&preset)).await?;
                panel_config::update(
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
            Action::Activate => {
                if preset.active {
                    return Ok(());
                }
                if preset.theme_id.is_some()
                    || panel_config::current(&mut *tx).await?.theme_id.is_some()
                {
                    require_theme_access(&actor)?;
                }
                panel_config::activate(&mut tx, id).await?;
                "panel_config.activated"
            }
            Action::Delete => {
                if preset.active {
                    return Err(Error::Conflict(
                        "Activate another preset before deleting this one",
                    ));
                }
                panel_config::delete(&mut tx, id).await?;
                "panel_config.deleted"
            }
        };
        let after = panel_config::lock(&mut tx, id).await?;
        self.inventory
            .record(
                &mut tx,
                Change {
                    actor_id: user.user_id,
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
