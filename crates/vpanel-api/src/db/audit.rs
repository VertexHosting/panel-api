use crate::db::Transaction;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, types::Json};

pub struct Event {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub target_user_id: Option<i64>,
    pub role_id: Option<i64>,
    pub action: &'static str,
    pub metadata: Value,
}

#[derive(Deserialize, Serialize)]
pub struct Profile {
    pub user_id: String,
    pub name: String,
    pub username: String,
    #[serde(skip_serializing)]
    pub email: String,
    pub use_gravatar: bool,
    #[serde(skip_deserializing)]
    pub profile_picture_url: Option<String>,
}

#[derive(sqlx::FromRow)]
pub struct Record {
    pub id: i64,
    pub actor_id: Option<i64>,
    pub target_user_id: Option<i64>,
    pub role_id: Option<i64>,
    pub action: String,
    pub metadata: Value,
    pub actor: Option<Json<Profile>>,
    pub target_user: Option<Json<Profile>>,
    pub role_name: Option<String>,
    pub panel_key_name: Option<String>,
    pub instance_name: Option<String>,
    pub vnode_label: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn record_audit_event(
    transaction: &mut Transaction<'_>,
    event: Event,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        INSERT INTO access_audit_log (id, actor_id, target_user_id, role_id, action, metadata)
        VALUES ($1, $2, $3, $4, $5, $6::text::jsonb)
        "#,
    )
    .bind(event.id)
    .bind(event.actor_id)
    .bind(event.target_user_id)
    .bind(event.role_id)
    .bind(event.action)
    .bind(event.metadata.to_string())
    .execute(&mut **transaction)
    .await?;

    Ok(())
}

pub async fn list_audit_events(
    pool: &PgPool,
    before: Option<i64>,
    limit: i64,
) -> Result<Vec<Record>, sqlx::Error> {
    sqlx::query_as(
        r#"
        WITH recent AS (
            SELECT id, actor_id, target_user_id, role_id, action, metadata, created_at
            FROM access_audit_log
            WHERE ($1::bigint IS NULL OR id < $1)
              AND action <> 'instance.console_requested'
            ORDER BY id DESC LIMIT $2
        )
        SELECT e.*,
            CASE WHEN a.id IS NOT NULL THEN jsonb_build_object(
                'user_id', a.id::text, 'name', a.name, 'username', a.username,
                'email', a.email, 'use_gravatar', a.use_gravatar
            ) END AS actor,
            CASE WHEN t.id IS NOT NULL THEN jsonb_build_object(
                'user_id', t.id::text, 'name', t.name, 'username', t.username,
                'email', t.email, 'use_gravatar', t.use_gravatar
            ) END AS target_user,
            r.name AS role_name, k.name AS panel_key_name,
            i.name AS instance_name, n.label AS vnode_label
        FROM recent e
        LEFT JOIN users a ON a.id = e.actor_id AND a.deleted_at IS NULL
        LEFT JOIN users t ON t.id = COALESCE(e.target_user_id,
            CASE WHEN e.metadata->>'resource' = 'workspace'
                THEN (e.metadata #>> '{details,user_id}')::bigint END
        ) AND t.deleted_at IS NULL
        LEFT JOIN roles r ON r.id = e.role_id
        LEFT JOIN panel_api_keys k ON k.id = (e.metadata->>'panel_api_key_id')::bigint
        LEFT JOIN instances i ON i.id = CASE WHEN e.metadata->>'resource' = 'instance'
            THEN (e.metadata->>'resource_id')::bigint END
        LEFT JOIN vnodes n ON n.id = CASE e.metadata->>'resource'
            WHEN 'vnode' THEN (e.metadata->>'resource_id')::bigint
            WHEN 'instance' THEN (e.metadata #>> '{details,vnode_id}')::bigint END
        ORDER BY e.id DESC
        "#,
    )
    .bind(before)
    .bind(limit)
    .fetch_all(pool)
    .await
}
