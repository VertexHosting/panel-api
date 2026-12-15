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
}

#[derive(Clone, Copy)]
pub enum Viewer {
    Admin(i64),
    Workspace(i64),
}

impl Viewer {
    fn user_id(self) -> i64 {
        match self {
            Self::Admin(user) | Self::Workspace(user) => user,
        }
    }

    fn is_admin(self) -> bool {
        matches!(self, Self::Admin(_))
    }
}

// Join the signed-in user's workspace grants in both views. Only the admin
// inventory can include instances outside their personal and shared access.
macro_rules! inventory {
    ($filter:literal) => {
        concat!(
            "SELECT i.id, i.vnode_id, i.remote_id, i.name, i.kind, i.owner_id,
                    u.username, u.name AS owner_name, n.label, n.maintenance_mode, w.id AS workspace_id,
                    w.name AS workspace_name, w.owner_id AS workspace_owner,
                    g.permissions, g.allowed, g.denied
             FROM instances i
             JOIN vnodes n ON i.vnode_id = n.id
             LEFT JOIN users u ON i.owner_id = u.id AND u.deleted_at IS NULL
             LEFT JOIN workspace_instances wi ON wi.instance_id = i.id
             LEFT JOIN workspaces w ON w.id = wi.workspace_id
             LEFT JOIN workspace_guest_access g ON g.instance_id = i.id AND g.user_id = $1
             WHERE ($2::boolean OR i.owner_id = $1 OR w.owner_id = $1 OR g.user_id IS NOT NULL) ",
            $filter
        )
    };
}

pub async fn list(
    pool: &sqlx::PgPool,
    viewer: Viewer,
    node: Option<i64>,
    before: Option<i64>,
    workspace: Option<i64>,
    personal: bool,
) -> Result<Vec<Instance>, sqlx::Error> {
    sqlx::query_as(inventory!(
        "AND ($3::bigint IS NULL OR i.vnode_id = $3)
         AND ($4::bigint IS NULL OR i.id < $4)
         AND ($5::bigint IS NULL OR w.id = $5)
         AND (NOT $6 OR (NOT $2 AND i.owner_id = $1))
         ORDER BY i.id DESC LIMIT 101"
    ))
    .bind(viewer.user_id())
    .bind(viewer.is_admin())
    .bind(node)
    .bind(before)
    .bind(workspace)
    .bind(personal)
    .fetch_all(pool)
    .await
}

pub async fn get<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    id: i64,
    viewer: Viewer,
) -> Result<Option<Instance>, sqlx::Error> {
    sqlx::query_as(inventory!("AND i.id = $3"))
        .bind(viewer.user_id())
        .bind(viewer.is_admin())
        .bind(id)
        .fetch_optional(executor)
        .await
}

#[derive(sqlx::FromRow)]
pub struct Registration {
    pub id: i64,
    pub name: String,
    pub remote_id: String,
}

pub async fn registration_page(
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

pub async fn registered(tx: &mut Transaction<'_>, node: i64) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS (SELECT FROM instances WHERE vnode_id=$1)")
        .bind(node)
        .fetch_one(&mut **tx)
        .await
}

pub async fn insert(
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

pub async fn assign(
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

pub async fn remove(tx: &mut Transaction<'_>, id: i64) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM instances WHERE id=$1")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn registrations(
    pool: &sqlx::PgPool,
    node: i64,
) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as("SELECT remote_id, id::text FROM instances WHERE vnode_id = $1")
        .bind(node)
        .fetch_all(pool)
        .await
}
