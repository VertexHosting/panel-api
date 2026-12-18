use super::{Actor, Error, Forbidden, ItemInput, Scope, VNodeService, db};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;

// The menu response has no field for source code, even for owners.
#[derive(Serialize)]
pub struct Item {
    id: String,
    menu_id: String,
    name: Option<String>,
    description: Option<String>,
    position: i32,
    #[serde(rename = "type")]
    item_type: db::MenuItemType,
    timeout_seconds: i32,
    options: Value,
    accent_color: Option<String>,
    confirm: bool,
    confirmation_msg: Option<String>,
    destructive: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl From<db::MenuItem> for Item {
    fn from(row: db::MenuItem) -> Self {
        Self {
            id: row.id.to_string(),
            menu_id: row.menu_id.to_string(),
            name: row.name,
            description: row.description,
            position: row.position,
            item_type: row.item_type,
            timeout_seconds: row.timeout_seconds,
            options: row.options,
            accent_color: row.accent_color,
            confirm: row.confirm,
            confirmation_msg: row.confirmation_message,
            destructive: row.destructive,
            created_at: row.created_at,
            updated_at: row.updated_at,
        }
    }
}

impl VNodeService {
    pub async fn menu_item_script(
        &self,
        actor: &Actor,
        scope: Scope,
        instance_id: i64,
        menu_id: i64,
        item_id: i64,
    ) -> Result<Option<String>, Error> {
        let (mut tx, menu, can_exec) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !can_exec {
            return Err(Forbidden("Reading menu scripts requires guest exec").into());
        }
        let item = db::get_item(&mut *tx, instance_id, menu_id, item_id)
            .await?
            .ok_or(Error::NotFound("Menu item not found"))?;
        self.record_menu_action(tx, actor, &menu, Some(item_id), "instance.menu_script_read")
            .await?;
        Ok(item.script)
    }

    pub async fn create_menu_item(
        &self,
        actor: &Actor,
        scope: Scope,
        instance_id: i64,
        menu_id: i64,
        input: ItemInput,
    ) -> Result<Item, Error> {
        let input = input.validate()?;
        let (mut tx, menu, can_exec) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !can_exec && input.script.is_some() {
            return Err(Forbidden("Creating menu scripts requires guest exec").into());
        }

        let id = self.context.next_id()?;
        let new = db::NewMenuItem {
            id,
            menu_id,
            fields: input.fields(),
        };
        if !db::create_item(&mut tx, instance_id, new).await? {
            return Err(Error::NotFound("Menu not found"));
        }
        let item = db::get_item(&mut *tx, instance_id, menu_id, id)
            .await?
            .ok_or(Error::NotFound("Menu item not found"))?;
        self.record_menu_action(tx, actor, &menu, Some(id), "instance.menu_item_created")
            .await?;
        Ok(item.into())
    }

    pub async fn update_menu_item(
        &self,
        actor: &Actor,
        scope: Scope,
        instance_id: i64,
        menu_id: i64,
        item_id: i64,
        input: ItemInput,
    ) -> Result<(), Error> {
        let input = input.validate()?;
        let (mut tx, menu, can_exec) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        // Replacing a scripted item with a label would erase its old script.
        if !can_exec
            && (input.script.is_some()
                || db::has_scripts(&mut tx, instance_id, menu_id, Some(item_id)).await?)
        {
            return Err(Forbidden("Changing menu scripts requires guest exec").into());
        }

        if !db::update_item(&mut tx, instance_id, menu_id, item_id, input.fields()).await? {
            return Err(Error::NotFound("Menu item not found"));
        }
        self.record_menu_action(
            tx,
            actor,
            &menu,
            Some(item_id),
            "instance.menu_item_updated",
        )
        .await
    }

    pub async fn move_menu_item(
        &self,
        actor: &Actor,
        scope: Scope,
        instance_id: i64,
        menu_id: i64,
        item_id: i64,
        position: i32,
    ) -> Result<(), Error> {
        let (mut tx, menu, _) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !db::move_item(&mut tx, instance_id, menu_id, item_id, position).await? {
            return Err(Error::Validation("Invalid menu item or position"));
        }
        self.record_menu_action(tx, actor, &menu, Some(item_id), "instance.menu_item_moved")
            .await
    }

    pub async fn delete_menu_item(
        &self,
        actor: &Actor,
        scope: Scope,
        instance_id: i64,
        menu_id: i64,
        item_id: i64,
    ) -> Result<(), Error> {
        let (mut tx, menu, can_exec) = self
            .begin_menu_edit(actor, scope, instance_id, menu_id)
            .await?;
        if !can_exec && db::has_scripts(&mut tx, instance_id, menu_id, Some(item_id)).await? {
            return Err(Forbidden("Deleting menu scripts requires guest exec").into());
        }
        db::delete_item(&mut tx, instance_id, menu_id, item_id)
            .await?
            .ok_or(Error::NotFound("Menu item not found"))?;
        self.record_menu_action(
            tx,
            actor,
            &menu,
            Some(item_id),
            "instance.menu_item_deleted",
        )
        .await
    }
}
