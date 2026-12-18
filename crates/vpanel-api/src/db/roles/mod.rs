pub mod access;
pub use crate::db::audit;
pub mod membership;
pub mod mutations;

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

pub async fn list<'e>(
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

pub async fn get<'e>(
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

pub async fn for_member<'e>(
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
