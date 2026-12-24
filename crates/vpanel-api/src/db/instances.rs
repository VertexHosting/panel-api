pub mod menu_imports;
pub mod menus;
pub mod preferences;

use super::Transaction;
use sqlx::{Executor, Postgres};

#[derive(sqlx::FromRow)]
pub struct Instance {
    pub id: i64,
    pub vnode_id: i64,
    pub remote_id: String,
    pub name: String,
    pub kind: Option<String>,
    pub owner_id: Option<i64>,
    pub workspace_id: Option<i64>,
    pub workspace_name: Option<String>,
    pub workspace_owner: Option<i64>,
    pub permissions: Option<String>,
    pub allowed: Option<String>,
    pub denied: Option<String>,
    pub username: Option<String>,
    pub owner_name: Option<String>,
    pub label: String,
    pub maintenance_mode: bool,
    pub is_favorite: bool,
    pub suspended: bool,
}

#[derive(Clone, Copy)]
pub enum Viewer {
    Admin(Option<i64>),
    Workspace(i64),
}

#[derive(serde::Deserialize)]
pub struct InstanceListFilter {
    vnode_id: Option<i64>,
    before: Option<i64>,
    workspace_id: Option<i64>,
    #[serde(default)]
    personal: bool,
    #[serde(default)]
    favorites: bool,
}

#[derive(sqlx::FromRow)]
pub struct Registration {
    pub id: i64,
    pub name: String,
    pub remote_id: String,
}

impl Viewer {
    fn user_id(self) -> Option<i64> {
        match self {
            Self::Admin(user) => user,
            Self::Workspace(user) => Some(user),
        }
    }

    fn is_admin(self) -> bool {
        matches!(self, Self::Admin(_))
    }
}

pub async fn list_instances(
    pool: &sqlx::PgPool,
    viewer: Viewer,
    filter: InstanceListFilter,
    limit: i64,
) -> Result<Vec<Instance>, sqlx::Error> {
    // A favorites-only cursor stays in the starred group even after an unstar.
    sqlx::query_as(concat!(
        include_str!("instances/visible_instances.sql"),
        "\nAND ($3::bigint IS NULL OR i.vnode_id = $3)
         AND ($4::bigint IS NULL OR (f.instance_id IS NOT NULL, i.id) < (
             $7::boolean OR EXISTS (
                 SELECT 1 FROM instance_favorites
                 WHERE user_id = $1 AND instance_id = $4
             ), $4
         ))
         AND ($5::bigint IS NULL OR w.id = $5)
         AND (NOT $6 OR (NOT $2 AND i.owner_id = $1))
         AND (NOT $7 OR f.instance_id IS NOT NULL)
         ORDER BY is_favorite DESC, i.id DESC LIMIT $8"
    ))
    .bind(viewer.user_id())
    .bind(viewer.is_admin())
    .bind(filter.vnode_id.filter(|_| viewer.is_admin()))
    .bind(filter.before)
    .bind(filter.workspace_id)
    .bind(filter.personal)
    .bind(filter.favorites)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get_instance<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
    viewer: Viewer,
) -> Result<Option<Instance>, sqlx::Error> {
    sqlx::query_as(concat!(
        include_str!("instances/visible_instances.sql"),
        "\nAND i.id = $3"
    ))
    .bind(viewer.user_id())
    .bind(viewer.is_admin())
    .bind(id)
    .fetch_optional(executor)
    .await
}

pub async fn list_instance_registrations(
    pool: &sqlx::PgPool,
    node: i64,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Registration>, sqlx::Error> {
    sqlx::query_as(
        "SELECT id, name, remote_id FROM instances
         WHERE vnode_id = $1 AND ($2::bigint IS NULL OR id < $2)
         ORDER BY id DESC LIMIT $3",
    )
    .bind(node)
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn vnode_has_instances(tx: &mut Transaction<'_>, node: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT FROM instances WHERE vnode_id=$1)")
        .bind(node)
        .fetch_one(&mut **tx)
        .await
}

pub async fn insert_instance(
    tx: &mut Transaction<'_>,
    id: i64,
    node: i64,
    remote: &str,
    name: &str,
    kind: Option<&str>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO instances (id,vnode_id,remote_id,name,kind)
        VALUES ($1,$2,$3,$4,$5) ON CONFLICT (vnode_id,remote_id) DO NOTHING",
    )
    .bind(id)
    .bind(node)
    .bind(remote)
    .bind(name)
    .bind(kind)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn rename_instance(
    tx: &mut Transaction<'_>,
    id: i64,
    name: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("UPDATE instances SET name = $2 WHERE id = $1")
        .bind(id)
        .bind(name)
        .execute(&mut **tx)
        .await?;

    Ok(result.rows_affected() == 1)
}

pub async fn assign_instance(
    tx: &mut Transaction<'_>,
    id: i64,
    owner: Option<i64>,
    workspace: Option<i64>,
) -> Result<bool, sqlx::Error> {
    // Removing the old link also clears all of its instance-specific overrides.
    sqlx::query("DELETE FROM workspace_instances WHERE instance_id = $1")
        .bind(id)
        .execute(&mut **tx)
        .await?;

    let result = sqlx::query(
        "UPDATE instances SET owner_id = $2
         WHERE id = $1 AND ($2::bigint IS NULL OR EXISTS (
             SELECT FROM users WHERE id = $2 AND email_verified_at IS NOT NULL
                 AND deleted_at IS NULL AND acc_disabled_at IS NULL
         ))",
    )
    .bind(id)
    .bind(owner)
    .execute(&mut **tx)
    .await?;
    if result.rows_affected() != 1 {
        return Ok(false);
    }
    if let Some(workspace) = workspace {
        let linked = sqlx::query(
            "INSERT INTO workspace_instances (instance_id, workspace_id)
             SELECT $1, w.id FROM workspaces w JOIN users u ON u.id = w.owner_id
             WHERE w.id = $2 AND u.deleted_at IS NULL AND u.acc_disabled_at IS NULL",
        )
        .bind(id)
        .bind(workspace)
        .execute(&mut **tx)
        .await?;
        return Ok(linked.rows_affected() == 1);
    }
    Ok(true)
}

pub async fn remove_instance(tx: &mut Transaction<'_>, id: i64) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM instances WHERE id=$1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(result.rows_affected() != 0)
}

pub async fn list_vnode_instance_ids(
    pool: &sqlx::PgPool,
    node: i64,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT remote_id, id::text FROM instances WHERE vnode_id = $1")
        .bind(node)
        .fetch_all(pool)
        .await
}

pub async fn set_instance_favorite(
    tx: &mut Transaction<'_>,
    favorite: bool,
    user_id: i64,
    instance_id: i64,
) -> Result<bool, sqlx::Error> {
    let result = if favorite {
        sqlx::query(
            r#"
                INSERT INTO instance_favorites (user_id, instance_id)
                VALUES ($1, $2)
                ON CONFLICT DO NOTHING
            "#,
        )
        .bind(user_id)
        .bind(instance_id)
        .execute(&mut **tx)
        .await?
    } else {
        sqlx::query(
            r#"
                DELETE FROM instance_favorites
                WHERE user_id = $1
                AND instance_id = $2
            "#,
        )
        .bind(user_id)
        .bind(instance_id)
        .execute(&mut **tx)
        .await?
    };

    Ok(result.rows_affected() != 0)
}

pub async fn is_instance_suspended(
    pool: &sqlx::PgPool,
    id: i64,
) -> Result<Option<bool>, sqlx::Error> {
    sqlx::query_scalar("SELECT suspended_at IS NOT NULL FROM instances WHERE id = $1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

pub async fn set_instance_suspension(
    tx: &mut Transaction<'_>,
    instance_id: i64,
    suspend: bool,
) -> Result<Option<(i64, String, bool)>, sqlx::Error> {
    sqlx::query_as(
        r#"
        WITH previous AS (
            SELECT id, suspended_at FROM instances WHERE id = $1 FOR UPDATE
        )
        UPDATE instances i
        SET suspended_at = CASE WHEN $2 THEN COALESCE(previous.suspended_at, NOW()) END
        FROM previous
        WHERE i.id = previous.id
        RETURNING i.vnode_id, i.remote_id, previous.suspended_at IS NOT NULL
        "#,
    )
    .bind(instance_id)
    .bind(suspend)
    .fetch_optional(&mut **tx)
    .await
}
