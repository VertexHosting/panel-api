pub mod access;
pub mod membership;

use crate::db::Transaction;
use chrono::{DateTime, Utc};
use sqlx::{Executor, Postgres};

#[derive(Clone, sqlx::FromRow)]
pub struct Role {
    pub id: i64,
    pub name: String,
    pub description: Option<String>,
    pub color_hex: Option<String>,
    pub kind: String,
    pub position: i32,
    pub permissions: String,
    pub instance_permissions: String,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub struct NewRole<'a> {
    pub id: i64,
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub color_hex: Option<&'a str>,
    pub kind: &'a str,
    pub position: i32,
    pub permissions: &'a str,
    pub instance_permissions: &'a str,
    pub created_by: Option<i64>,
}

pub struct UpdateRole<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub color_hex: Option<&'a str>,
    pub permissions: &'a str,
    pub instance_permissions: &'a str,
}

pub async fn list_roles<'e>(
    executor: impl Executor<'e, Database = Postgres>,
) -> Result<Vec<Role>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, name, description, color_hex, kind, position,
            permissions::text AS permissions, instance_permissions::text AS instance_permissions,
            created_by, created_at, updated_at
        FROM roles ORDER BY position
        "#,
    )
    .fetch_all(executor)
    .await
}

pub async fn get_role<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
) -> Result<Option<Role>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, name, description, color_hex, kind, position,
            permissions::text AS permissions, instance_permissions::text AS instance_permissions,
            created_by, created_at, updated_at
        FROM roles WHERE id = $1
        "#,
    )
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn list_user_roles<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    user_id: i64,
) -> Result<Vec<Role>, sqlx::Error> {
    sqlx::query_as(
        r#"
        SELECT id, name, description, color_hex, kind, position,
            permissions::text AS permissions, instance_permissions::text AS instance_permissions,
            created_by, created_at, updated_at
        FROM roles
        WHERE kind = 'everyone' OR EXISTS (
            SELECT 1 FROM user_roles WHERE user_id = $1 AND role_id = roles.id
        )
        ORDER BY position
        "#,
    )
    .bind(user_id)
    .fetch_all(executor)
    .await
}

pub async fn create_role(
    transaction: &mut Transaction<'_>,
    input: NewRole<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO roles (id, name, description, color_hex, kind, position, permissions, instance_permissions, created_by)
        VALUES ($1, $2, $3, $4, $5, $6, $7::text::numeric, $8::text::numeric, $9)
        "#,
    )
    .bind(input.id)
    .bind(input.name)
    .bind(input.description)
    .bind(input.color_hex)
    .bind(input.kind)
    .bind(input.position)
    .bind(input.permissions)
    .bind(input.instance_permissions)
    .bind(input.created_by)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn make_role_space(
    transaction: &mut Transaction<'_>,
    position: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE roles SET position = position + 1, updated_at = NOW() WHERE position >= $1",
    )
    .bind(position)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn update_role(
    transaction: &mut Transaction<'_>,
    id: i64,
    input: UpdateRole<'_>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE roles SET name = $2, description = $3, color_hex = $4,
            permissions = $5::text::numeric, instance_permissions = $6::text::numeric,
            updated_at = NOW()
        WHERE id = $1
        "#,
    )
    .bind(id)
    .bind(input.name)
    .bind(input.description)
    .bind(input.color_hex)
    .bind(input.permissions)
    .bind(input.instance_permissions)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn move_role(
    transaction: &mut Transaction<'_>,
    id: i64,
    old: i32,
    new: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE roles SET position = CASE
            WHEN id = $1 THEN $3
            WHEN $3 < $2 AND position >= $3 AND position < $2 THEN position + 1
            WHEN $3 > $2 AND position <= $3 AND position > $2 THEN position - 1
            ELSE position END,
            updated_at = NOW()
        WHERE id = $1 OR position BETWEEN LEAST($2, $3) AND GREATEST($2, $3)
        "#,
    )
    .bind(id)
    .bind(old)
    .bind(new)
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn delete_role(
    transaction: &mut Transaction<'_>,
    id: i64,
    position: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM roles WHERE id = $1")
        .bind(id)
        .execute(&mut **transaction)
        .await?;

    sqlx::query("UPDATE roles SET position = position - 1, updated_at = NOW() WHERE position > $1")
        .bind(position)
        .execute(&mut **transaction)
        .await?;

    Ok(())
}
