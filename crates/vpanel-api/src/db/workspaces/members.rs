use crate::db::Transaction;
use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::{Executor, PgPool, Postgres};

#[derive(sqlx::FromRow, Serialize)]
pub struct Member {
    pub id: String,
    pub user_id: String,
    pub username: String,
    pub name: String,
    pub permissions: String,
    pub accepted_at: Option<DateTime<Utc>>,
    pub expires_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Invitation {
    pub id: String,
    pub workspace_id: String,
    pub name: String,
    pub owner: String,
    pub owner_name: String,
    pub inviter: String,
    pub inviter_name: String,
    pub permissions: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow, Serialize)]
pub struct Override {
    pub user_id: String,
    pub instance_id: String,
    pub allowed: String,
    pub denied: String,
}

pub async fn list_workspace_members<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    workspace: i64,
) -> Result<Vec<Member>, sqlx::Error> {
    sqlx::query_as(
        "SELECT m.id::text, m.user_id::text, u.username, u.name, m.permissions::text,
                m.accepted_at, m.expires_at
         FROM workspace_members m JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = $1 AND (m.accepted_at IS NOT NULL OR m.expires_at > now())
         ORDER BY lower(u.name), lower(u.username)",
    )
    .bind(workspace)
    .fetch_all(executor)
    .await
}

pub async fn list_workspace_invitations(
    pool: &PgPool,
    user: i64,
) -> Result<Vec<Invitation>, sqlx::Error> {
    sqlx::query_as(
        "SELECT m.id::text, m.workspace_id::text, w.name, u.username AS owner, u.name AS owner_name,
                sender.username AS inviter, sender.name AS inviter_name,
                m.permissions::text, m.expires_at
         FROM workspace_members m
         JOIN workspaces w ON w.id = m.workspace_id
         JOIN users u ON u.id = w.owner_id
         JOIN users sender ON sender.id = m.invited_by
         WHERE m.user_id = $1 AND m.accepted_at IS NULL AND m.expires_at > now()
         ORDER BY m.id DESC",
    )
    .bind(user)
    .fetch_all(pool)
    .await
}

pub async fn find_workspace_invitee(
    tx: &mut Transaction<'_>,
    identifier: &str,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT id FROM users WHERE (lower(username) = lower($1) OR lower(email) = lower($1))
          AND email_verified_at IS NOT NULL AND deleted_at IS NULL AND acc_disabled_at IS NULL",
    )
    .bind(identifier)
    .fetch_optional(&mut **tx)
    .await
}

pub async fn invite_workspace_member(
    tx: &mut Transaction<'_>,
    workspace: i64,
    id: i64,
    user: i64,
    actor: i64,
    permissions: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT INTO workspace_members (workspace_id, id, user_id, invited_by, permissions)
         VALUES ($1, $2, $3, $4, $5::text::numeric)
         ON CONFLICT (workspace_id, user_id) DO UPDATE SET
            id = excluded.id, invited_by = excluded.invited_by, permissions = excluded.permissions,
            invited_at = excluded.invited_at, expires_at = excluded.expires_at
         WHERE workspace_members.accepted_at IS NULL AND workspace_members.expires_at <= now()",
    )
    .bind(workspace)
    .bind(id)
    .bind(user)
    .bind(actor)
    .bind(permissions)
    .execute(&mut **tx)
    .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn respond_to_workspace_invitation(
    tx: &mut Transaction<'_>,
    user: i64,
    id: i64,
    accept: bool,
) -> Result<Option<i64>, sqlx::Error> {
    let query = if accept {
        "UPDATE workspace_members SET accepted_at = now()
         WHERE id = $1 AND user_id = $2 AND accepted_at IS NULL AND expires_at > clock_timestamp()
         RETURNING workspace_id"
    } else {
        "DELETE FROM workspace_members WHERE id = $1 AND user_id = $2 AND accepted_at IS NULL RETURNING workspace_id"
    };
    sqlx::query_scalar(query)
        .bind(id)
        .bind(user)
        .fetch_optional(&mut **tx)
        .await
}

pub async fn set_workspace_permissions(
    tx: &mut Transaction<'_>,
    workspace: i64,
    user: i64,
    permissions: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE workspace_members SET permissions = $3::text::numeric
         WHERE workspace_id = $1 AND user_id = $2 AND accepted_at IS NOT NULL",
    )
    .bind(workspace)
    .bind(user)
    .bind(permissions)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn cancel_sent_invitations(
    tx: &mut Transaction<'_>,
    workspace: i64,
    user: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM workspace_members
         WHERE workspace_id = $1 AND invited_by = $2 AND accepted_at IS NULL",
    )
    .bind(workspace)
    .bind(user)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn remove_workspace_member(
    tx: &mut Transaction<'_>,
    workspace: i64,
    user: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM workspace_members WHERE workspace_id = $1 AND user_id = $2")
        .bind(workspace)
        .bind(user)
        .execute(&mut **tx)
        .await?;
    cancel_sent_invitations(tx, workspace, user).await
}

pub async fn list_instance_overrides<'e>(
    executor: impl Executor<'e, Database = Postgres>,
    workspace: i64,
    user: i64,
) -> Result<Vec<Override>, sqlx::Error> {
    sqlx::query_as(
        "SELECT user_id::text, instance_id::text, allowed::text, denied::text
         FROM workspace_instance_overrides WHERE workspace_id = $1 AND user_id = $2",
    )
    .bind(workspace)
    .bind(user)
    .fetch_all(executor)
    .await
}

pub async fn set_instance_override(
    tx: &mut Transaction<'_>,
    workspace: i64,
    user: i64,
    instance: i64,
    allowed: &str,
    denied: &str,
) -> Result<(), sqlx::Error> {
    if allowed == "0" && denied == "0" {
        sqlx::query(
            "DELETE FROM workspace_instance_overrides
             WHERE workspace_id = $1 AND user_id = $2 AND instance_id = $3",
        )
        .bind(workspace)
        .bind(user)
        .bind(instance)
        .execute(&mut **tx)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO workspace_instance_overrides (workspace_id,user_id,instance_id,allowed,denied)
             VALUES ($1,$2,$3,$4::text::numeric,$5::text::numeric)
             ON CONFLICT (workspace_id,user_id,instance_id) DO UPDATE
             SET allowed = excluded.allowed, denied = excluded.denied"
        )
    .bind(workspace)
    .bind(user)
    .bind(instance)
    .bind(allowed)
    .bind(denied)
    .execute(&mut **tx)
    .await?;
    }
    Ok(())
}

pub async fn list_visible_overrides(
    tx: &mut Transaction<'_>,
    workspace: i64,
    viewer: i64,
) -> Result<Vec<Override>, sqlx::Error> {
    sqlx::query_as(
        "SELECT o.user_id::text, o.instance_id::text, o.allowed::text, o.denied::text
         FROM workspace_instance_overrides o JOIN workspaces w ON w.id = o.workspace_id
         WHERE o.workspace_id = $1 AND (w.owner_id = $2 OR EXISTS (
             SELECT FROM workspace_guest_access g WHERE g.instance_id = o.instance_id AND g.user_id = $2
         ))"
    )
    .bind(workspace)
    .bind(viewer)
    .fetch_all(&mut **tx)
    .await
}

pub async fn get_workspace_permissions(
    tx: &mut Transaction<'_>,
    workspace: i64,
    user: i64,
    pending: bool,
) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT permissions::text FROM workspace_members
         WHERE workspace_id = $1 AND user_id = $2 AND (accepted_at IS NULL) = $3",
    )
    .bind(workspace)
    .bind(user)
    .bind(pending)
    .fetch_optional(&mut **tx)
    .await
}
