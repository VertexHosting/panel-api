//! Order changes lock the parent row first, even when the list is empty.
//! The caller owns the transaction and commits after all changes are complete.

use crate::db::Transaction;
use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};

#[derive(Clone, sqlx::FromRow)]
pub struct Menu {
    pub id: i64,
    pub instance_id: i64,
    pub application_id: Option<String>,

    pub name: String,
    pub description: Option<String>,
    pub position: i32,

    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewMenu<'a> {
    pub id: i64,
    pub instance_id: i64,
    pub application_id: Option<&'a str>,

    pub name: &'a str,
    pub description: Option<&'a str>,
    pub created_by: Option<i64>,
}

#[derive(Clone, Copy, sqlx::Type, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MenuItemType {
    InputInt,
    InputStr,
    Select,
    Bool,
    Slider,
    Button,
    Label,
    #[serde(rename = "readonly")]
    #[sqlx(rename = "readonly")]
    ReadOnly,
    Progress,
    Badge,
    #[serde(rename = "separator")]
    #[sqlx(rename = "separator")]
    SeparatorIBarelyKnowHer,
}

#[derive(sqlx::FromRow)]
pub struct MenuItem {
    pub id: i64,
    pub menu_id: i64,

    pub name: Option<String>,
    pub description: Option<String>,
    pub position: i32,

    pub script: Option<String>,
    pub timeout_seconds: i32,
    pub options: serde_json::Value,

    #[sqlx(rename = "type")]
    pub item_type: MenuItemType,
    pub accent_color: Option<String>,
    pub confirm: bool,
    #[sqlx(rename = "confirmation_msg")]
    pub confirmation_message: Option<String>,
    pub destructive: bool,

    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewMenuItem<'a> {
    pub id: i64,
    pub menu_id: i64,
    pub fields: ItemFields<'a>,
}

pub struct ItemFields<'a> {
    pub name: Option<&'a str>,
    pub description: Option<&'a str>,

    pub script: Option<&'a str>,
    pub timeout_seconds: i32,
    pub options: &'a serde_json::Map<String, serde_json::Value>,

    pub item_type: MenuItemType,
    pub accent_color: Option<&'a str>,
    pub confirm: bool,
    pub confirmation_msg: Option<&'a str>,
    pub destructive: bool,
}

pub async fn lock_instance(
    tx: &mut Transaction<'_>,
    instance_id: i64,
) -> Result<bool, sqlx::Error> {
    let instance = sqlx::query("SELECT id FROM instances WHERE id = $1 FOR UPDATE")
        .bind(instance_id)
        .fetch_optional(&mut **tx)
        .await?;

    Ok(instance.is_some())
}

pub async fn lock_menu(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
) -> Result<bool, sqlx::Error> {
    let menu =
        sqlx::query("SELECT id FROM instance_menus WHERE instance_id = $1 AND id = $2 FOR UPDATE")
            .bind(instance_id)
            .bind(menu_id)
            .fetch_optional(&mut **tx)
            .await?;

    Ok(menu.is_some())
}

pub async fn list_menus<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    instance_id: i64,
    application_id: Option<&str>,
) -> Result<Vec<Menu>, sqlx::Error> {
    // None selects only instance-level menus, where application_id is NULL.
    sqlx::query_as(
        r#"
        SELECT id, instance_id, application_id, name, description, position,
               created_by, created_at, updated_at
        FROM instance_menus
        WHERE instance_id = $1 AND application_id IS NOT DISTINCT FROM $2
        ORDER BY position, id
        "#,
    )
    .bind(instance_id)
    .bind(application_id)
    .fetch_all(executor)
    .await
}

pub async fn get_menu<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    instance_id: i64,
    menu_id: i64,
) -> Result<Option<Menu>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, instance_id, application_id, name, description, position,
               created_by, created_at, updated_at
        FROM instance_menus
        WHERE id = $1 AND instance_id = $2
        "#,
    )
    .bind(menu_id)
    .bind(instance_id)
    .fetch_optional(executor)
    .await
}

/// Append to the instance or application's menu list. Returns false if the instance is missing.
pub async fn create_menu(
    tx: &mut Transaction<'_>,
    input: NewMenu<'_>,
) -> Result<bool, sqlx::Error> {
    if !lock_instance(tx, input.instance_id).await? {
        return Ok(false);
    }

    let position = next_menu_position(tx, input.instance_id, input.application_id).await?;

    sqlx::query(
        r#"
        INSERT INTO instance_menus (id, instance_id, application_id, name,
                                    description, position, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        "#,
    )
    .bind(input.id)
    .bind(input.instance_id)
    .bind(input.application_id)
    .bind(input.name)
    .bind(input.description)
    .bind(position)
    .bind(input.created_by)
    .execute(&mut **tx)
    .await?;

    Ok(true)
}

pub async fn update_menu(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    name: &str,
    description: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        UPDATE instance_menus
        SET name = $1, description = $2, updated_at = NOW()
        WHERE id = $3
          AND instance_id = $4
        "#,
    )
    .bind(name)
    .bind(description)
    .bind(menu_id)
    .bind(instance_id)
    .execute(&mut **tx)
    .await?;

    Ok(result.rows_affected() != 0)
}

/// Move within the menu's own instance or application. A missing menu or
/// out-of-range destination returns false without changing any positions.
pub async fn move_menu(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    position: i32,
) -> Result<bool, sqlx::Error> {
    if position < 0 || !lock_instance(tx, instance_id).await? {
        return Ok(false);
    }

    let Some(menu) = get_menu(&mut **tx, instance_id, menu_id).await? else {
        return Ok(false);
    };

    if position == menu.position {
        return Ok(true);
    }

    let application_id = menu.application_id.as_deref();
    if position >= next_menu_position(tx, instance_id, application_id).await? {
        return Ok(false);
    }

    // Only the menus between the old and new positions shift by one.
    sqlx::query(
        r#"
        UPDATE instance_menus
        SET position = CASE
                WHEN id = $1 THEN $3
                WHEN $3 < $2 THEN position + 1
                ELSE position - 1
            END,
            updated_at = NOW()
        WHERE instance_id = $4
          AND application_id IS NOT DISTINCT FROM $5
          AND position BETWEEN LEAST($2::int, $3::int) AND GREATEST($2, $3)
        "#,
    )
    .bind(menu_id)
    .bind(menu.position)
    .bind(position)
    .bind(instance_id)
    .bind(application_id)
    .execute(&mut **tx)
    .await?;

    Ok(true)
}

/// Close the gap and return the deleted menu's previous position and application.
pub async fn delete_menu(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
) -> Result<Option<(i32, Option<String>)>, sqlx::Error> {
    if !lock_instance(tx, instance_id).await? {
        return Ok(None);
    }

    let deleted: Option<(i32, Option<String>)> = sqlx::query_as(
        r#"
        DELETE FROM instance_menus m
        WHERE m.id = $1
          AND m.instance_id = $2
        RETURNING m.position, m.application_id
        "#,
    )
    .bind(menu_id)
    .bind(instance_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some((position, application_id)) = &deleted {
        shift_menus_after_delete(tx, instance_id, application_id.as_deref(), *position).await?;
    }

    Ok(deleted)
}

/// Check for scripts before a change that could remove one, including a cascading delete.
pub async fn menu_has_scripts(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    item_id: Option<i64>,
) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT EXISTS (
            SELECT 1
            FROM instance_menu_items i
            JOIN instance_menus m ON m.id = i.menu_id
            WHERE m.instance_id = $1 AND i.menu_id = $2
              AND ($3::bigint IS NULL OR i.id = $3)
              AND i.script IS NOT NULL
        )
        "#,
    )
    .bind(instance_id)
    .bind(menu_id)
    .bind(item_id)
    .fetch_one(&mut **tx)
    .await
}

/// Only fetch the layout. The editor reads source separately after checking guest exec.
pub async fn list_menu_items<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    instance_id: i64,
    menu_id: i64,
) -> Result<Vec<MenuItem>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT i.id, i.menu_id, i.name, i.description, i.position, NULL::text AS script, i.timeout_seconds,
               i.options, i.type, i.accent_color, i.confirm, i.confirmation_msg,
               i.destructive, i.created_at, i.updated_at
        FROM instance_menu_items i
        JOIN instance_menus m ON m.id = i.menu_id
        WHERE i.menu_id = $1 AND m.instance_id = $2
        ORDER BY i.position, i.id
        "#,
    )
    .bind(menu_id)
    .bind(instance_id)
    .fetch_all(executor)
    .await
}

pub async fn get_menu_item<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    instance_id: i64,
    menu_id: i64,
    item_id: i64,
) -> Result<Option<MenuItem>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT i.id, i.menu_id, i.name, i.description, i.position, i.script, i.timeout_seconds,
               i.options, i.type, i.accent_color, i.confirm, i.confirmation_msg,
               i.destructive, i.created_at, i.updated_at
        FROM instance_menu_items i
        JOIN instance_menus m ON m.id = i.menu_id
        WHERE i.menu_id = $1 AND m.instance_id = $2 AND i.id = $3
        "#,
    )
    .bind(menu_id)
    .bind(instance_id)
    .bind(item_id)
    .fetch_optional(executor)
    .await
}

/// Keep the batch in menu order and cap the total script text held by one request.
pub async fn list_menu_getters(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    max_bytes: usize,
) -> Result<Option<Vec<MenuItem>>, sqlx::Error> {
    use futures_util::TryStreamExt;

    let mut rows = sqlx::query_as::<_, MenuItem>(
        r#"
        SELECT i.id, i.menu_id, i.name, i.description, i.position, i.script, i.timeout_seconds,
               i.options, i.type, i.accent_color, i.confirm, i.confirmation_msg,
               i.destructive, i.created_at, i.updated_at
        FROM instance_menu_items i
        JOIN instance_menus m ON m.id = i.menu_id
        WHERE i.menu_id = $1 AND m.instance_id = $2
          AND i.type IN ('input_int', 'input_str', 'select', 'bool', 'slider', 'readonly', 'progress', 'badge')
        ORDER BY i.position, i.id
        "#,
    )
    .bind(menu_id)
    .bind(instance_id)
    .fetch(&mut **tx);

    let mut items = Vec::new();
    let mut bytes = 0;
    while let Some(item) = rows.try_next().await? {
        bytes += item.script.as_ref().map_or(0, String::len);
        if bytes > max_bytes {
            return Ok(None);
        }
        items.push(item);
    }
    Ok(Some(items))
}

/// Append to the menu. Returns false if the menu is missing from this instance.
pub async fn create_menu_item(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    input: NewMenuItem<'_>,
) -> Result<bool, sqlx::Error> {
    if !lock_menu(tx, instance_id, input.menu_id).await? {
        return Ok(false);
    }

    let position = next_item_position(tx, input.menu_id).await?;
    let fields = input.fields;

    sqlx::query(
        r#"
        INSERT INTO instance_menu_items (id, menu_id, name, description, position, script,
                                         timeout_seconds, options, type, accent_color,
                                         confirm, confirmation_msg, destructive)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
        "#,
    )
    .bind(input.id)
    .bind(input.menu_id)
    .bind(fields.name)
    .bind(fields.description)
    .bind(position)
    .bind(fields.script)
    .bind(fields.timeout_seconds)
    .bind(sqlx::types::Json(fields.options))
    .bind(fields.item_type)
    .bind(fields.accent_color)
    .bind(fields.confirm)
    .bind(fields.confirmation_msg)
    .bind(fields.destructive)
    .execute(&mut **tx)
    .await?;

    Ok(true)
}

pub async fn update_menu_item(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    item_id: i64,
    input: ItemFields<'_>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        r#"
        UPDATE instance_menu_items i
        SET
            name = $1, description = $2, script = $3,
            timeout_seconds = $4, options = $5, type = $6, accent_color = $7,
            confirm = $8, confirmation_msg = $9, destructive = $10, updated_at = NOW()
        FROM instance_menus m
        WHERE m.id = i.menu_id
          AND i.id = $11
          AND i.menu_id = $12
          AND m.instance_id = $13
        "#,
    )
    .bind(input.name) // 1
    .bind(input.description) // 2
    .bind(input.script) // 3
    .bind(input.timeout_seconds) // 4
    .bind(sqlx::types::Json(input.options)) // 5
    .bind(input.item_type) // 6
    .bind(input.accent_color) // 7
    .bind(input.confirm) // 8
    .bind(input.confirmation_msg) // 9
    .bind(input.destructive) // 10
    .bind(item_id) // 11
    .bind(menu_id) // 12
    .bind(instance_id) // 13
    .execute(&mut **tx)
    .await?;

    Ok(result.rows_affected() != 0)
}

/// Move within one menu. A missing item or out-of-range destination returns false.
pub async fn move_menu_item(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    item_id: i64,
    position: i32,
) -> Result<bool, sqlx::Error> {
    if position < 0 || !lock_menu(tx, instance_id, menu_id).await? {
        return Ok(false);
    }

    // The parent lock already established that the menu belongs to this instance.
    let current: Option<i32> = sqlx::query_scalar(
        "SELECT position FROM instance_menu_items WHERE menu_id = $1 AND id = $2",
    )
    .bind(menu_id)
    .bind(item_id)
    .fetch_optional(&mut **tx)
    .await?;

    let Some(current) = current else {
        return Ok(false);
    };

    if position == current {
        return Ok(true);
    }

    if position >= next_item_position(tx, menu_id).await? {
        return Ok(false);
    }

    sqlx::query(
        r#"
        UPDATE instance_menu_items
        SET position = CASE
                WHEN id = $1 THEN $3
                WHEN $3 < $2 THEN position + 1
                ELSE position - 1
            END,
            updated_at = NOW()
        WHERE menu_id = $4
          AND position BETWEEN LEAST($2::int, $3::int) AND GREATEST($2, $3)
        "#,
    )
    .bind(item_id)
    .bind(current)
    .bind(position)
    .bind(menu_id)
    .execute(&mut **tx)
    .await?;

    Ok(true)
}

/// Close the gap and return the deleted item's previous position.
pub async fn delete_menu_item(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    menu_id: i64,
    item_id: i64,
) -> Result<Option<i32>, sqlx::Error> {
    if !lock_menu(tx, instance_id, menu_id).await? {
        return Ok(None);
    }

    let deleted = sqlx::query_scalar(
        r#"
        DELETE FROM instance_menu_items i
        USING instance_menus m
        WHERE i.menu_id = m.id
          AND i.id = $1
          AND m.id = $2
          AND m.instance_id = $3
        RETURNING i.position
        "#,
    )
    .bind(item_id)
    .bind(menu_id)
    .bind(instance_id)
    .fetch_optional(&mut **tx)
    .await?;

    if let Some(position) = deleted {
        shift_items_after_delete(tx, menu_id, position).await?;
    }

    Ok(deleted)
}

async fn next_menu_position(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    application_id: Option<&str>,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT COALESCE(MAX(position), -1) + 1
        FROM instance_menus
        WHERE instance_id = $1
          AND application_id IS NOT DISTINCT FROM $2
        "#,
    )
    .bind(instance_id)
    .bind(application_id)
    .fetch_one(&mut **tx)
    .await
}

async fn shift_menus_after_delete(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    application_id: Option<&str>,
    deleted_position: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE instance_menus m
        SET position = position - 1, updated_at = NOW()
        WHERE m.instance_id = $1
          AND m.position > $2
          AND m.application_id IS NOT DISTINCT FROM $3
        "#,
    )
    .bind(instance_id)
    .bind(deleted_position)
    .bind(application_id)
    .execute(&mut **tx)
    .await?;

    Ok(())
}

async fn next_item_position(tx: &mut Transaction<'_>, menu_id: i64) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(
        r#"
        SELECT COALESCE(MAX(position), -1) + 1
        FROM instance_menu_items
        WHERE menu_id = $1
        "#,
    )
    .bind(menu_id)
    .fetch_one(&mut **tx)
    .await
}

async fn shift_items_after_delete(
    tx: &mut Transaction<'_>,
    menu_id: i64,
    deleted_position: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE instance_menu_items i
        SET position = position - 1, updated_at = NOW()
        WHERE i.menu_id = $1
          AND i.position > $2
        "#,
    )
    .bind(menu_id)
    .bind(deleted_position)
    .execute(&mut **tx)
    .await?;

    Ok(())
}
