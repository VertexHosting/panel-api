use super::{
    Actor, AuditEvent, MenuInput, MenuItemInput, Permission, ServiceError, Transaction, db,
};
use crate::{
    response::ApiError,
    services::{blueprints::BlueprintService, context::ServiceContext},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use vertex_blueprint::{MenuItem, MenuItemType, MenuScope, Package};

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct DefaultMenus(Vec<DefaultMenu>);

#[derive(Deserialize, Serialize)]
struct DefaultMenu {
    scope: MenuScope,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    application: Option<String>,
    menu: MenuInput,
    items: Vec<MenuItemInput>,
}

impl DefaultMenus {
    // The package reader accepts arbitrary JSON options. Check vPanel's control
    // settings during preview and library upload as well as at creation.
    pub(crate) fn validate_options(package: &Package) -> Result<(), ApiError> {
        for menu in &package.manifest().menus {
            for item in &menu.items {
                super::values::validate_options(item_type(item.kind), &item.options)?;
            }
        }
        Ok(())
    }

    pub(crate) fn read(package: &Package) -> Result<Self, ApiError> {
        let mut menus = Vec::new();
        for definition in &package.manifest().menus {
            let menu = MenuInput {
                name: definition.name.clone(),
                description: definition.description.clone(),
            }
            .validate()?;
            let mut items = Vec::new();
            for item in &definition.items {
                items.push(read_item(package, item)?);
            }
            menus.push(DefaultMenu {
                scope: definition.scope,
                application: definition.application.clone(),
                menu,
                items,
            });
        }
        Ok(Self(menus))
    }

    pub(super) fn targets(&self) -> super::MenuImportTargets {
        super::MenuImportTargets {
            application_keys: self
                .0
                .iter()
                .filter_map(|menu| menu.application.clone())
                .collect(),
            instance: self.0.iter().any(|m| m.scope == MenuScope::Instance),
            application: self.0.iter().any(|m| m.scope == MenuScope::Application),
        }
    }

    pub(super) fn has_scripts(&self) -> bool {
        self.0
            .iter()
            .any(|menu| menu.items.iter().any(|item| item.script.is_some()))
    }

    pub(crate) fn authorize(&self, actor: &Actor) -> Result<(), ServiceError> {
        for menu in &self.0 {
            actor.require(match menu.scope {
                MenuScope::Instance => Permission::InstancesMenusManage,
                MenuScope::Application => Permission::InstancesAppMenusManage,
            })?;
            if menu.items.iter().any(|item| item.script.is_some()) {
                actor.require(Permission::InstancesExec)?;
            }
        }
        Ok(())
    }

    pub(crate) async fn insert(
        self,
        context: &ServiceContext,
        tx: &mut Transaction<'_>,
        instance_id: i64,
        remote_id: &str,
        actor: crate::services::sessions::Principal,
    ) -> Result<(), ServiceError> {
        if self.0.is_empty() {
            return Ok(());
        }
        let menu_count = self.0.len();
        let mut item_count = 0;
        for definition in self.0 {
            let application_id = match definition.scope {
                MenuScope::Instance => None,
                MenuScope::Application => Some(vertex_blueprint::application_id(
                    remote_id,
                    definition
                        .application
                        .as_deref()
                        .unwrap_or(vertex_blueprint::MAIN_APPLICATION),
                )),
            };
            let menu_id = context.next_id()?;
            let menu = db::NewMenu {
                id: menu_id,
                instance_id,
                application_id: application_id.as_deref(),
                name: &definition.menu.name,
                description: definition.menu.description.as_deref(),
                created_by: actor.user_id(),
            };
            if !db::create_menu(tx, menu).await? {
                return Err(ServiceError::NotFound("Instance not found"));
            }
            for item in definition.items {
                let new = db::NewMenuItem {
                    id: context.next_id()?,
                    menu_id,
                    fields: item.fields(),
                };
                if !db::create_menu_item(tx, instance_id, new).await? {
                    return Err(ServiceError::NotFound("Menu not found"));
                }
                item_count += 1;
            }
        }
        context
            .record_audit_event(
                tx,
                AuditEvent {
                    actor,
                    resource: "instance",
                    resource_id: instance_id,
                    action: "instance.menus_imported",
                    details: json!({"menus": menu_count, "items": item_count}),
                },
            )
            .await
    }
}

fn item_type(kind: MenuItemType) -> db::MenuItemType {
    match kind {
        MenuItemType::InputInt => db::MenuItemType::InputInt,
        MenuItemType::InputStr => db::MenuItemType::InputStr,
        MenuItemType::Select => db::MenuItemType::Select,
        MenuItemType::Bool => db::MenuItemType::Bool,
        MenuItemType::Slider => db::MenuItemType::Slider,
        MenuItemType::Button => db::MenuItemType::Button,
        MenuItemType::Label => db::MenuItemType::Label,
        MenuItemType::ReadOnly => db::MenuItemType::ReadOnly,
        MenuItemType::Progress => db::MenuItemType::Progress,
        MenuItemType::Badge => db::MenuItemType::Badge,
        MenuItemType::Separator => db::MenuItemType::SeparatorIBarelyKnowHer,
    }
}

fn read_item(package: &Package, item: &MenuItem) -> Result<MenuItemInput, ApiError> {
    let script = package
        .menu_script(item)
        .map_err(BlueprintService::invalid_blueprint)?;
    let input = MenuItemInput {
        name: item.name.clone(),
        description: item.description.clone(),
        item_type: item_type(item.kind),
        script: script.map(str::to_owned),
        timeout_seconds: i32::from(item.timeout_seconds),
        options: item.options.clone(),
        accent_color: item.accent_color.clone(),
        confirm: item.confirm,
        confirmation_msg: item.confirmation_msg.clone(),
        destructive: item.destructive,
    };
    Ok(input.validate()?)
}
